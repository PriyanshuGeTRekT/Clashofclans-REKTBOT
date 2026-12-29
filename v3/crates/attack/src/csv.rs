//! Playing an attack script (script.rs). The script's own spells are checked after each drop; every spell it does not use
//! is planned when its first troops go in and cast while it runs.
use crate::bar::{self, Bar, Card, Kind, Look};
use crate::fight::{Fight, MAX_PAGES};
use crate::geometry::{self as geo, EDGES};
use crate::roles::{spell_plan, Aim};
use crate::script::{self, dice, Drop, Line, Lines, Script};
use core3::{paths, say, Pt, Res};
use std::collections::{HashMap, HashSet};

pub const DEFAULT: &str = "PHMOD-DragLoon";
/// rewards move the cards: this often it is checked that they are where they were
const LOOK_EVERY: f64 = 4.0;
/// a card is about 125 px wide
const MOVED: i32 = 45;
/// a planned spell this late is cast between two drops, not only while the script waits
const LATE: f64 = 3.0;
/// more copies of a spell than the script casts come from here on
const EXTRA_AFTER: f64 = 14.0;
/// a card this far right: more may follow beyond the edge
const BAR_FULL: i32 = 1417;

/// One spell's drops in a row: checked together after the last one.
struct Group {
    key: String,
    /// both cards a spell can have; None: in colour, but the number can't be read
    slots: Vec<(Pt, Option<i64>)>,
    have: i64,
    points: Vec<Pt>,
    chosen: Option<usize>,
}

struct Run<'r, 'b> {
    f: &'r mut Fight<'b>,
    script: &'r Script,
    lines: Lines,
    main: usize,
    red: bool,
    bar: Bar,
    left: HashMap<String, i64>,
    heroes: Vec<Card>,
    told: HashSet<String>,
    chosen: Option<String>,
    ended: bool,
    looked: f64,
    every: f64,
    planned: bool,
    at: usize,
    spell: Option<Group>,
    scrolls: bool,
}

/// The names of the scripts there are, for the settings window.
pub fn names() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(paths::app("CSV/Attack")).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv"))).filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
    out.sort();
    out
}

pub fn load(name: &str) -> Option<Script> {
    let safe = !name.contains(['/', '\\', ':']);
    let bytes = std::fs::read(paths::app("CSV/Attack").join(format!("{name}.csv"))).ok().filter(|_| safe)?;
    Some(script::parse(&String::from_utf8_lossy(&bytes)))
}

pub fn run(f: &mut Fight, name: &str) -> Res<()> {
    let Some(script) = load(name) else {
        say!("[CSV] Script not found: {name}");
        return f.open_with_what_is_there("script");
    };
    let bar = f.read()?;
    let (main, why) = script.main_side(f.found, &mut dice);
    let red = if f.b.cfg().on("CSV_USE_REDLINE") { f.red_line().cloned() } else { None };
    let lines = script::lines(&script, main, red.as_ref(), &mut dice);
    say!("[CSV] Script {name}: main side {} ({why}), {} lines on the {}", script::side_name(main), lines.near.len(), match &red {
        Some(l) => format!("red line, {:.0} px inside the outer edges on average", l.average()),
        None => "outer edges".into(),
    });
    // the army's front for everything the script does not place itself
    let middle = geo::middle(EDGES[main]);
    f.front.side = EDGES[main];
    f.front.centre = geo::whole(red.as_ref().map_or(middle, |l| l.move_in(main, middle)));
    let left = totals(&bar);
    let looked = f.b.now();
    let mut r = Run {
        f, script: &script, lines, main, red: red.is_some(), bar, left, heroes: vec![], told: HashSet::new(), chosen: None, ended: false,
        looked, every: LOOK_EVERY, planned: false, at: 0, spell: None, scrolls: false,
    };
    r.play()
}

fn totals(bar: &Bar) -> HashMap<String, i64> {
    let mut m = HashMap::new();
    for c in bar.cards.iter().filter(|c| c.known() && matches!(c.kind, Kind::Troop | Kind::Spell)) {
        *m.entry(c.name.clone()).or_default() += c.n();
    }
    m
}

fn near_by(p: Pt) -> Pt {
    (p.0 + fastrand::i32(-2..=2), p.1 + fastrand::i32(-2..=2))
}

impl Run<'_, '_> {
    fn play(&mut self) -> Res<()> {
        let script = self.script;
        for (i, l) in script.lines.iter().enumerate() {
            self.at = i;
            if self.f.over()? {
                return Ok(());
            }
            match l {
                Line::Make(_) => {}
                Line::Drop(d) => self.drop(d)?,
                Line::Wait(t) => self.wait(t.pick(&mut dice) as f64 / 1000.0)?,
                Line::Recalc => {
                    self.check_spell()?;
                    self.read()?;
                }
            }
            if self.ended {
                return Ok(());
            }
        }
        self.check_spell()?;
        if !self.heroes.is_empty() {
            self.f.b.wait(self.f.ability_delay(1.0))?;
            self.looked = 0.0; // an open reward window would take the taps
            self.sync(None)?;
            let heroes = self.heroes.clone();
            self.f.use_heroes(&heroes)?;
        }
        Ok(())
    }

    // ---- the bar ----

    fn read(&mut self) -> Res<()> {
        let now = self.f.read()?;
        let by = now.moved_since(&self.bar);
        // a hero on the map no longer looks like his card
        for h in &mut self.heroes {
            h.x = now.find(&h.name).map_or(h.x + by, |c| c.x);
        }
        if by.abs() > MOVED {
            say!("[CSV] The cards moved by {by} px, bar read again");
        }
        (self.left, self.bar) = (totals(&now), now);
        self.looked = self.f.b.now();
        self.chosen = None;
        Ok(())
    }

    /// Every few seconds: pick a reward that waits, and read the bar again when the cards moved.
    fn sync(&mut self, key: Option<&str>) -> Res<()> {
        let begin = self.f.b.now();
        if begin - self.looked < self.every {
            return Ok(());
        }
        self.check_spell()?;
        let begin = self.f.b.now().max(begin);
        let claimed = self.f.claim_reward()?;
        let mut moved = claimed;
        let cards: Vec<Pt> = self.bar.cards.iter().filter(|c| Some(c.name.as_str()) == key).map(Card::at).collect();
        // with two cards of a spell its twin is not a move
        if let (false, Some(key), [at]) = (moved, key, &cards[..]) {
            let f = self.f.see()?;
            moved = bar::near(&self.f.b.vision, &f, key, at.0, self.f.is_small()).is_some_and(|p| (p.0 - at.0).abs() > MOVED);
        }
        self.looked = self.f.b.now();
        if !claimed {
            // where a screenshot takes a second this looks less often, so the script is not held up
            self.every = (5.0 * (self.looked - begin)).max(LOOK_EVERY);
        }
        if moved {
            self.read()?;
        }
        Ok(())
    }

    /// The card a script means, when it is in the bar.
    fn card(&self, short: &str) -> Option<Card> {
        if short == "ANYS" {
            return self.bar.siege().cloned();
        }
        self.bar.find(script::card_name(short)?).cloned()
    }

    fn tell(&mut self, what: &str, text: String) {
        if self.told.insert(what.into()) {
            say!("[CSV] {text}");
        }
    }

    fn choose(&mut self, c: &Card) -> Res<()> {
        if self.chosen.as_ref() != Some(&c.name) {
            self.f.tap(c.at())?;
            self.f.b.wait(0.08)?;
            self.chosen = Some(c.name.clone());
        }
        Ok(())
    }

    // ---- dropping ----

    fn drop(&mut self, d: &Drop) -> Res<()> {
        let count = d.count.pick(&mut dice);
        if self.spell.as_ref().is_some_and(|s| self.card(&d.troop).map_or(true, |c| c.name != s.key)) {
            self.check_spell()?;
        }
        if d.troop == "REMAIN" {
            return self.drop_rest(d);
        }
        self.cast_planned(LATE)?;
        if let Some(c) = self.card(&d.troop) {
            self.sync(Some(&c.name))?;
        }
        let Some(c) = self.card(&d.troop) else {
            self.tell(&d.troop, format!("{} not in the troop bar, skipping its drops", d.troop));
            return Ok(());
        };
        // with an army the script is not made for, its Rage would go onto an empty field
        if c.kind == Kind::Spell && !self.planned && spell_plan(&c.name).aim != Aim::Core {
            self.tell(&c.name, format!("{} waits for the first troops", c.title()));
            return Ok(());
        }
        let lines: Vec<Vec<Pt>> = d.lines.iter().filter_map(|n| self.lines.near.get(n).cloned()).collect();
        let Some(first) = lines.first() else {
            say!("[CSV] DROP {}: lines {:?} were not made", d.troop, d.lines);
            return Ok(());
        };
        let after = d.after.pick(&mut dice) as f64 / 1000.0;
        match c.kind {
            Kind::Hero | Kind::Siege => {
                if let Some(p) = d.places.first().and_then(|i| script::place(first, *i)) {
                    self.drop_single(&c, p)?;
                }
                self.sleep(after, true)
            }
            Kind::Spell => {
                let points: Vec<Pt> = d.split(count).into_iter().flat_map(|(i, n)| {
                    lines.iter().filter_map(move |l| script::place(l, i)).flat_map(move |p| std::iter::repeat_n(p, n.max(0) as usize)).collect::<Vec<_>>()
                }).collect();
                self.cast(&c, &points, d.tap_wait.pick(&mut dice) as f64 / 1000.0)?;
                self.sleep(after, false)
            }
            Kind::Troop => {
                self.drop_line(&c, d, &lines, count)?;
                self.troops_are_in()?;
                self.sleep(after, true)
            }
        }
    }

    fn drop_single(&mut self, c: &Card, at: Pt) -> Res<()> {
        say!("[CSV] {} at {at:?}", c.title());
        self.f.tap(c.at())?;
        self.f.b.wait(0.08)?;
        self.f.tap_exact(at)?;
        self.f.b.wait(0.1)?;
        self.chosen = None;
        if c.kind == Kind::Hero {
            self.heroes.push(c.clone());
        }
        Ok(())
    }

    fn drop_line(&mut self, c: &Card, d: &Drop, lines: &[Vec<Pt>], count: i64) -> Res<()> {
        let mut taps: Vec<(Pt, f64)> = vec![];
        for (i, n) in d.split(count.clamp(0, 300)) {
            for p in lines.iter().filter_map(|l| script::place(l, i)) {
                let pause = d.tap_wait.pick(&mut dice) as f64 / 1000.0;
                taps.extend((0..n).map(|_| (near_by(p), pause)));
            }
            if let Some(last) = taps.last_mut() {
                last.1 += d.place_wait.pick(&mut dice) as f64 / 1000.0;
            }
        }
        let had = self.left.get(&c.name).copied().unwrap_or(0);
        self.choose(c)?;
        self.f.tap_timed(&taps)?;
        let expected = (had - taps.len() as i64).max(0);
        self.left.insert(c.name.clone(), expected);
        self.drop_refused(c, expected, d)
    }

    /// Troops the game refused inside the red line go in at the same places of the outer edge.
    fn drop_refused(&mut self, c: &Card, expected: i64, d: &Drop) -> Res<()> {
        if !self.red {
            return Ok(());
        }
        self.f.b.wait(0.3)?;
        let left = self.f.count(c.at())?;
        if left <= expected {
            if left > 0 {
                self.left.insert(c.name.clone(), left);
            }
            return Ok(());
        }
        let points: Vec<Pt> = d.lines.iter().filter_map(|n| self.lines.far.get(n)).flat_map(|l| d.places.iter().filter_map(|i| script::place(l, *i))).collect();
        if points.is_empty() {
            return Ok(());
        }
        say!("[CSV] {} {} were refused (red line), dropping them on the outer edge", left - expected, c.title());
        self.choose(c)?;
        let taps: Vec<_> = (0..(left - expected) as usize).map(|i| (near_by(points[i % points.len()]), 0.06)).collect();
        self.f.tap_timed(&taps)
    }

    /// REMAIN: every troop still in the bar.
    fn drop_rest(&mut self, d: &Drop) -> Res<()> {
        self.read()?;
        let lines: Vec<&Vec<Pt>> = d.lines.iter().filter_map(|n| self.lines.near.get(n)).collect();
        let points: Vec<Pt> = lines.iter().flat_map(|l| d.places.iter().filter_map(|i| script::place(l, *i))).collect();
        if points.is_empty() {
            return Ok(());
        }
        let cards: Vec<Card> = self.bar.of(Kind::Troop).filter(|c| c.known() && c.n() > 0).cloned().collect();
        for c in cards {
            say!("[CSV] REMAIN: {} x{}", c.title(), c.n());
            self.choose(&c)?;
            let taps: Vec<_> = (0..c.n() as usize).map(|i| (near_by(points[i % points.len()]), 0.04)).collect();
            self.f.tap_timed(&taps)?;
            self.left.insert(c.name.clone(), 0);
            self.drop_refused(&c, 0, d)?;
        }
        self.troops_are_in()
    }

    // ---- spells the script does not cast ----

    /// Copies the script itself still casts from here on.
    fn own_spells(&self) -> HashMap<String, i64> {
        let mut out = HashMap::new();
        for l in &self.script.lines[self.at + 1..] {
            let Line::Drop(d) = l else { continue };
            if let Some(key) = script::card_name(&d.troop).filter(|k| k.starts_with("spell_")) {
                let lines = d.lines.iter().filter(|n| self.lines.near.contains_key(*n)).count() as i64;
                *out.entry(key.to_string()).or_default() += d.count.1 * lines;
            }
        }
        out
    }

    fn troops_are_in(&mut self) -> Res<()> {
        if std::mem::replace(&mut self.planned, true) {
            return Ok(());
        }
        self.f.started(0.0);
        self.scrolls = self.bar.cards.iter().any(|c| c.x >= BAR_FULL);
        let own = self.own_spells();
        for page in 0..=if self.scrolls { MAX_PAGES } else { 0 } {
            if !self.f.go(page)? {
                break;
            }
            let (f, bar) = (self.f.see()?, self.f.read()?);
            self.f.plan_page_except(&f, &bar, page, &own, EXTRA_AFTER);
        }
        self.f.go(0)?;
        say!("[CSV] The first troops are in ({})", script::side_name(self.main));
        if self.scrolls { self.read() } else { Ok(()) }
    }

    fn cast_planned(&mut self, late: f64) -> Res<()> {
        if !self.f.overdue(late) {
            return Ok(());
        }
        self.check_spell()?;
        self.f.cast_due(None)?;
        self.chosen = None;
        Ok(())
    }

    // ---- the script's own spells ----

    fn slots(&mut self, key: &str) -> Res<Vec<(Pt, Option<i64>)>> {
        let f = self.f.see()?;
        let look = Look::new(&f);
        Ok(self.bar.cards.iter().filter(|c| c.is(key)).map(|c| {
            let n = bar::count(&self.f.b.vision, &f, c.at(), self.f.is_small());
            (c.at(), if n.is_none() && !look.is_grey(c.at()) { None } else { Some(n.unwrap_or(0).max(0)) })
        }).collect())
    }

    fn cast(&mut self, c: &Card, points: &[Pt], pause: f64) -> Res<()> {
        let mut g = match self.spell.take() {
            Some(g) => g,
            None => {
                let slots = self.slots(&c.name)?;
                Group { key: c.name.clone(), have: slots.iter().filter_map(|s| s.1).sum(), slots, points: vec![], chosen: None }
            }
        };
        for p in points {
            let Some(i) = g.slots.iter().position(|s| s.1.map_or(true, |n| n > 0)) else {
                say!("[CSV] {}: none left for this drop", c.title());
                break;
            };
            if g.chosen != Some(i) || self.chosen.as_ref() != Some(&g.key) {
                self.f.tap(g.slots[i].0)?;
                self.f.b.wait(0.2)?;
                (g.chosen, self.chosen) = (Some(i), Some(g.key.clone()));
            }
            self.f.tap_exact(near_by(*p))?;
            self.f.b.wait(pause.max(0.12))?;
            if let Some(n) = &mut g.slots[i].1 {
                *n -= 1;
            }
            g.points.push(*p);
        }
        self.left.insert(g.key.clone(), g.slots.iter().filter_map(|s| s.1).sum());
        self.spell = Some(g);
        Ok(())
    }

    /// After the last drop of a spell: did its number go down? What did not go in is tried once more.
    fn check_spell(&mut self) -> Res<()> {
        let Some(g) = self.spell.take().filter(|g| !g.points.is_empty() && g.slots.iter().all(|s| s.1.is_some())) else { return Ok(()) };
        self.f.b.wait(0.3)?;
        self.f.touched();
        // a window for choosing a reward hides the bar, and would take the taps
        if self.f.claim_reward()? {
            self.read()?;
        }
        let slots = self.slots(&g.key)?;
        let now: i64 = slots.iter().filter_map(|s| s.1).sum();
        let missed = g.points.len() as i64 - (g.have - now);
        if missed <= 0 || slots.is_empty() {
            return Ok(());
        }
        say!("[CSV] {missed}x {} did not go in, trying again", g.key.trim_start_matches("spell_"));
        let mut todo = g.points[g.points.len() - (missed as usize).min(g.points.len())..].iter();
        for (at, n) in slots {
            let part: Vec<_> = todo.by_ref().take(n.unwrap_or(0) as usize).map(|p| (near_by(*p), 0.2)).collect();
            if !part.is_empty() {
                self.f.tap(at)?;
                self.f.b.wait(0.4)?;
                self.f.tap_timed(&part)?;
            }
        }
        self.chosen = None;
        self.left.insert(g.key, (now - missed).max(0));
        Ok(())
    }

    // ---- waiting ----

    /// `cast`: planned spells may be cast meanwhile, another card is chosen then.
    fn sleep(&mut self, seconds: f64, cast: bool) -> Res<()> {
        let end = self.f.b.now() + seconds;
        while self.f.b.now() < end {
            if cast && seconds >= 1.0 {
                self.cast_planned(0.0)?;
            }
            if self.f.over()? {
                return Ok(());
            }
            self.f.b.wait((end - self.f.b.now()).clamp(0.0, 0.5))?;
        }
        Ok(())
    }

    fn wait(&mut self, seconds: f64) -> Res<()> {
        self.check_spell()?;
        let (end, mut looked) = (self.f.b.now() + seconds, 0.0);
        while self.f.b.now() < end {
            if self.f.b.now() - looked >= self.every / 4.0 {
                if self.f.b.vision.is_battle_end(&*self.f.see()?) {
                    say!("[CSV] Battle ended while waiting, stopping the script");
                    self.ended = true;
                    return Ok(());
                }
                looked = self.f.b.now();
            }
            self.sync(None)?;
            self.cast_planned(0.0)?;
            self.f.b.wait((end - self.f.b.now()).clamp(0.0, 0.5))?;
        }
        Ok(())
    }
}
