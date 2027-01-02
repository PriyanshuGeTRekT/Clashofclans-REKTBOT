//! 50% Loot Maxxing: the storages on the outside and one star in some 15 seconds instead of a whole attack. All dragons go
//! in at once round three sides, the heroes on the fourth, every Earthquake on the core; at about 50% the battle is ended.
//! Times, places and order change from attack to attack.
use crate::around::{hero_places, left_corner, likely, on_troops, spread, top_corner, uniform, way_round, wobble};
use crate::bar::{Bar, Card, Kind, Look};
use crate::drops::midpoint;
use crate::fight::Fight;
use crate::geometry::{self as geo, BASE_MIDDLE, P, SIDES};
use crate::waves::{self, Group, Waves};
use crate::{air::log_bar, finish};
use core3::{lost, say, Config, Pt, Res};

const MAIN: [&str; 3] = ["troop_edragon", "troop_dragon", "troop_super_dragon"];
const HEROES: [&str; 6] = ["hero_queen", "hero_king", "hero_warden", "hero_prince", "hero_rc", "hero_duke"];
/// on the core
const CORE: [&str; 2] = ["spell_equake", "spell_zap"];
/// on the way of the troops or the heroes
const WAY: [&str; 6] = ["spell_heroic", "spell_rage", "spell_haste", "spell_heal", "spell_jump", "spell_invis"];
const FOR_TROOPS: [&str; 3] = ["spell_rage", "spell_haste", "spell_heal"];
/// just ahead of the troops
const SUPPORT: [&str; 4] = ["spell_freeze", "spell_totem", "spell_iceblock", "spell_poison"];
/// over the heroes, late
const LATE: [&str; 3] = ["spell_revive", "spell_recall", "spell_overgrowth"];
/// px inside the line where the troops meet the first buildings, and where support goes
const MEET: f64 = 125.0;
const AHEAD: f64 = 215.0;
/// how many when the number of the main card can't be read
const FULL: i64 = 11;

struct Loot<'r, 'b> {
    f: &'r mut Fight<'b>,
    bar: Bar,
    loose: bool,
    /// the core, with room for the spread of the spells
    core: P,
    /// where troops went in
    drops: Vec<Pt>,
    cast: Vec<i32>,
    /// where most heroes went in
    heroes_from: P,
    heroes: Vec<Card>,
    /// a reward window lay over the battle: some taps may not have reached the map
    covered: bool,
}

pub fn run(f: &mut Fight) -> Res<()> {
    let cfg = f.b.cfg();
    let unknown = !cfg.has("LOOTMAX_USE_UNKNOWN") || cfg.on("LOOTMAX_USE_UNKNOWN");
    let mut bar = read_bar(f)?;
    if !unknown {
        bar.cards.retain(Card::known);
    }
    if !bar.has_army() {
        let shot = f.see()?;
        f.b.save_picture(&shot, "lootmax_bar_unrecognised");
        return lost("the battle bar shows no troop or hero card");
    }
    log_bar("lootmax", &bar);
    let core = geo::f(geo::free_near(f.found.unwrap_or(BASE_MIDDLE), 50));
    let loose = cfg.on("LOOTMAX_HUMANIZE");
    let mut l = Loot { f, bar, loose, core, drops: vec![], cast: vec![], heroes_from: top_corner(), heroes: vec![], covered: false };
    l.attack(&cfg)?;
    say!("[LOOTMAX] Everything is in");
    l.finish(&cfg)
}

/// The bar while the battle screen may still come up.
fn read_bar(f: &mut Fight) -> Res<Bar> {
    let end = f.b.now() + 8.0;
    for n in 1.. {
        let bar = f.read()?;
        if bar.has_army() || f.b.now() > end {
            return Ok(bar);
        }
        if n == 3 {
            f.small = None; // its size may come from a bad screenshot
        }
        f.b.wait(0.6)?;
    }
    f.read()
}

impl Loot<'_, '_> {
    fn pause(&mut self, a: f64, b: f64) -> Res<()> {
        self.f.b.wait(likely(a, b, self.loose))
    }

    fn cards(&self, kind: Kind) -> Vec<Card> {
        self.bar.of(kind).cloned().collect()
    }

    fn attack(&mut self, cfg: &Config) -> Res<()> {
        let mut kept = self.troops(cfg)?;
        self.reward()?;
        self.heroes()?;
        self.reward()?;
        self.way_spells()?;
        self.core_spells()?;
        self.reward()?;
        self.support_spells()?;
        self.reward()?;
        if cfg.on("LOOTMAX_USE_ABILITIES") && !self.heroes.is_empty() {
            self.pause(1.0, 3.5)?;
            let mut heroes = self.heroes.clone();
            if self.loose {
                fastrand::shuffle(&mut heroes);
            }
            for h in heroes {
                self.f.use_heroes(&[h])?;
                self.pause(0.4, 1.4)?;
            }
        }
        self.late_spells()?;
        self.reward()?;
        if !kept.is_empty() {
            for g in &mut kept {
                g.card = self.bar.find(&g.card.name).filter(|_| g.card.known()).unwrap_or(&g.card).clone();
            }
            say!("[LOOTMAX] the troops kept back");
            self.drop_wave(&kept)?;
        }
        self.hidden()?;
        self.left_over()?;
        self.reward()?;
        if self.covered || self.waiting()? { self.f.play_bar("left behind").map(|_| ()) } else { Ok(()) }
    }

    /// Is a hero or the siege machine still in the bar? Then the game refused the place.
    fn waiting(&mut self) -> Res<bool> {
        if !self.f.ready()? || self.f.is_small() {
            return Ok(false);
        }
        let (shot, now) = (self.f.see()?, self.f.read()?);
        let look = Look::new(&shot);
        let mine = |c: &Card| self.bar.find(&c.name).is_some();
        Ok(now.of(Kind::Hero).any(|c| mine(c) && look.hero_waits(c.at())) || now.siege().is_some_and(|c| mine(c) && !look.siege_is_out(c.x)))
    }

    /// Pick a reward that waits, and follow the cards it moved.
    fn reward(&mut self) -> Res<()> {
        let old: Vec<i32> = self.bar.cards.iter().map(|c| c.x).collect();
        if self.f.reward_between(&mut self.bar)? {
            self.covered = true;
            let now = |x: i32| old.iter().position(|o| *o == x).map_or(x, |i| self.bar.cards[i].x);
            self.cast.iter_mut().for_each(|x| *x = now(*x));
            self.heroes.iter_mut().for_each(|h| h.x = now(h.x));
        }
        Ok(())
    }

    // ---- troops ----

    /// All troops round three sides. Returns those kept for the end.
    fn troops(&mut self, cfg: &Config) -> Res<Vec<Group<Card, P>>> {
        let cards = self.cards(Kind::Troop);
        let main = MAIN.iter().find_map(|m| self.bar.find(m)).or_else(|| cards.iter().rev().max_by_key(|c| c.n())).cloned();
        let frame = self.f.see()?;
        let look = Look::new(&frame);
        let groups: Vec<Group<Card, P>> = cards.iter().map(|c| {
            let is_main = main.as_ref() == Some(c);
            let n = match c.n() {
                0 if is_main && !look.is_grey(c.at()) => FULL,
                n => n.min(300),
            };
            let mut at = spread(&way_round(self.loose), n as usize, self.loose);
            if is_main && self.loose && fastrand::bool() {
                at.reverse();
            }
            Group { card: c.clone(), main: is_main, at }
        }).collect();
        let staged = waves::options(cfg);
        let all = Waves { count: 1, pause: 0.0, keep: 0, main_first: true };
        let (waves, kept) = waves::plan(groups, staged.unwrap_or(all));
        for (i, wave) in waves.iter().enumerate() {
            if staged.is_some() {
                if i > 0 {
                    self.f.b.wait(staged.unwrap_or(all).pause)?;
                }
                say!("[LOOTMAX] wave {} of {}", i + 1, waves.len());
            }
            self.drop_wave(wave)?;
        }
        self.f.started(0.0);
        if kept.is_empty() {
            self.left_over()?;
        } else {
            say!("[LOOTMAX] kept for the end: {}", kept.iter().map(|g| format!("{}x {}", g.at.len(), g.card.title())).collect::<Vec<_>>().join(", "));
        }
        Ok(kept)
    }

    fn drop_wave(&mut self, wave: &[Group<Card, P>]) -> Res<()> {
        for g in wave {
            say!("[LOOTMAX] {}x {} round three sides", g.at.len(), g.card.title());
            // a place on a button stays out: the look at what is left places that troop
            let at: Vec<Pt> = g.at.iter().filter_map(|p| [wobble(*p, 14.0, self.loose), wobble(*p, 0.0, false)].into_iter().find(|q| geo::is_free(*q))).collect();
            let taps: Vec<(Pt, f64)> = at.iter().map(|p| (*p, likely(0.0, 0.08, self.loose))).collect();
            self.f.tap(g.card.at())?;
            self.pause(0.12, 0.3)?;
            self.f.tap_timed(&taps)?;
            self.drops.extend(at);
            self.pause(0.1, 0.4)?;
        }
        Ok(())
    }

    /// What the game refused goes in on the usual sides.
    fn left_over(&mut self) -> Res<()> {
        if !self.f.ready()? {
            return Ok(());
        }
        let ref_point = geo::whole(self.core);
        let side = SIDES[geo::nearest_side(ref_point, &SIDES)];
        let cards = self.cards(Kind::Troop);
        self.f.drop_missing(&cards, side, geo::nearest(ref_point, side, 160.0), 320.0)
    }

    // ---- heroes ----

    fn heroes(&mut self) -> Res<()> {
        let mut heroes: Vec<Card> = HEROES.iter().filter_map(|h| self.bar.find(h).cloned()).collect();
        // one the pictures don't know yet has the frame of a hero
        heroes.extend(self.bar.of(Kind::Hero).filter(|c| !HEROES.contains(&c.name.as_str())).cloned());
        if self.loose && heroes.len() > 2 && fastrand::f64() < 0.3 {
            let i = fastrand::usize(0..heroes.len() - 1);
            heroes.swap(i, i + 1);
        }
        let names: Vec<&str> = heroes.iter().map(|h| h.name.as_str()).collect();
        let places = hero_places(&names, self.loose);
        self.pause(0.7, 1.6)?;
        let mut siege = self.bar.siege().cloned();
        let with = if self.loose && !heroes.is_empty() { fastrand::usize(0..heroes.len()) } else { 0 };
        say!("[LOOTMAX] heroes: {}{}", heroes.iter().map(Card::title).collect::<Vec<_>>().join(", "), siege.as_ref().map_or(String::new(), |s| format!(" + {} (siege machine)", s.title())));
        for (i, (h, p)) in heroes.iter().zip(&places).enumerate() {
            self.put(h, *p, 10.0)?;
            self.pause(0.35, 0.9)?;
            if i == with {
                if let Some(s) = siege.take() {
                    self.put(&s, *p, 14.0)?;
                    self.pause(0.3, 0.8)?;
                }
            }
        }
        if let Some(s) = siege {
            self.put(&s, geo::between(left_corner(), top_corner(), 0.8), 14.0)?;
        }
        // the heroes walk in from where most of them are
        let near = |p: &P| places.iter().filter(|q| geo::dist(*p, **q) < 220.0).count();
        if let Some(p) = places.iter().rev().max_by_key(|p| near(p)) {
            self.heroes_from = *p;
        }
        self.heroes = heroes;
        Ok(())
    }

    fn put(&mut self, c: &Card, p: P, r: f64) -> Res<()> {
        self.f.tap(c.at())?;
        self.pause(0.08, 0.2)?;
        self.f.tap_exact(wobble(p, r, self.loose))
    }

    // ---- spells ----

    fn on_way(&self, start: f64, step: f64, i: usize) -> P {
        geo::between(self.heroes_from, geo::f(BASE_MIDDLE), (start + i as f64 * step).min(0.85))
    }

    /// Cards of this spell that were not cast yet and hold some.
    fn spells(&self, name: &str) -> Vec<Card> {
        self.bar.of(Kind::Spell).filter(|c| c.is(name) && !self.cast.contains(&c.x)).cloned().collect()
    }

    fn throw(&mut self, c: &Card, at: &[P], r: f64, gap: (f64, f64), label: &str) -> Res<()> {
        self.cast.push(c.x);
        say!("[LOOTMAX] {}x {} {label}", at.len(), c.title());
        self.f.tap(c.at())?;
        self.pause(0.1, 0.25)?;
        let taps: Vec<_> = at.iter().map(|p| (wobble(*p, r, self.loose), likely(gap.0, gap.1, self.loose))).collect();
        self.f.tap_timed(&taps)
    }

    /// A card in colour holds at least one.
    fn copies(&mut self, c: &Card) -> Res<usize> {
        let f = self.f.see()?;
        Ok(if c.n() == 0 && Look::new(&f).is_grey(c.at()) { 0 } else { c.n().clamp(1, 40) as usize })
    }

    /// On the groups of troops; with heroes on the map and four or more, one goes to them. False without any troops.
    fn throw_on_troops(&mut self, c: &Card, depth: f64, label: &str) -> Res<bool> {
        let n = self.copies(c)?;
        let for_heroes = (!self.heroes.is_empty() && n >= 4) as usize;
        let mut at = on_troops(&self.drops, n - for_heroes.min(n), depth);
        if at.is_empty() {
            return Ok(n == 0);
        }
        if for_heroes == 1 {
            at.push(self.on_way(0.3, 0.0, 0));
        }
        self.throw(c, &at, 22.0, (0.08, 0.3), label)?;
        Ok(true)
    }

    fn throw_on_way(&mut self, c: &Card, start: f64, step: f64, label: &str) -> Res<()> {
        let at: Vec<P> = (0..self.copies(c)?).map(|i| self.on_way(start, step, i)).collect();
        if at.is_empty() { Ok(()) } else { self.throw(c, &at, 22.0, (0.08, 0.3), label) }
    }

    fn way_spells(&mut self) -> Res<()> {
        let mut waited = false;
        for name in WAY {
            for c in self.spells(name) {
                if !std::mem::replace(&mut waited, true) {
                    self.pause(0.6, 1.5)?;
                }
                if FOR_TROOPS.contains(&name) && self.throw_on_troops(&c, MEET, "on the troops")? {
                    continue;
                }
                self.throw_on_way(&c, uniform(0.25, 0.35, self.loose), 0.12, "on the heroes' way")?;
            }
        }
        // a new spell: a boost, a heal and damage all do some good there
        for c in self.cards(Kind::Spell).into_iter().filter(|c| !c.known()) {
            self.pause(0.3, 0.9)?;
            self.throw_on_way(&c, uniform(0.4, 0.6, self.loose), 0.1, "on the heroes' way")?;
        }
        Ok(())
    }

    fn core_spells(&mut self) -> Res<()> {
        let mut first = true;
        for name in CORE {
            for c in self.spells(name) {
                let n = self.copies(&c)?;
                if n == 0 {
                    continue;
                }
                let (a, b) = if std::mem::replace(&mut first, false) { (0.6, 1.6) } else { (0.2, 0.6) };
                self.pause(a, b)?;
                // with a number that can't be read, all an army can hold
                let n = if c.count.is_none() && name == "spell_equake" { FULL as usize } else { n };
                self.throw(&c, &vec![self.core; n], 36.0, (0.02, 0.10), "on the core")?;
            }
        }
        Ok(())
    }

    fn support_spells(&mut self) -> Res<()> {
        let mut waited = false;
        for name in SUPPORT {
            for c in self.spells(name) {
                if !std::mem::replace(&mut waited, true) {
                    self.pause(2.0, 4.0)?;
                }
                if self.throw_on_troops(&c, AHEAD, "ahead of the troops")? {
                    continue;
                }
                let turn = if self.loose { uniform(0.0, std::f64::consts::TAU, true) } else { 0.0 };
                let at: Vec<P> = (0..self.copies(&c)?).map(|i| {
                    let a = turn + i as f64 * 2.1;
                    (self.core.0 + 55.0 * a.cos(), self.core.1 + 40.0 * a.sin())
                }).collect();
                self.throw(&c, &at, 22.0, (0.08, 0.3), "on the core")?;
            }
        }
        Ok(())
    }

    /// Revive and the like over the heroes further on, then everything not cast yet.
    fn late_spells(&mut self) -> Res<()> {
        let mut waited = false;
        for name in LATE {
            for c in self.spells(name) {
                if !std::mem::replace(&mut waited, true) {
                    self.pause(1.5, 3.5)?;
                }
                self.throw_on_way(&c, uniform(0.55, 0.69, self.loose), 0.08, "over the heroes")?;
            }
        }
        for c in self.cards(Kind::Spell).into_iter().filter(|c| c.known()) {
            if self.cast.contains(&c.x) {
                continue;
            }
            self.pause(0.3, 0.9)?;
            if !self.throw_on_troops(&c, MEET + 40.0, "on the troops")? {
                let n = self.copies(&c)?;
                self.throw(&c, &vec![self.core; n], 22.0, (0.08, 0.3), "on the core")?;
            }
        }
        Ok(())
    }

    /// What lies beyond the right end of the bar. Troops go where a hero went in: a place the game accepts.
    fn hidden(&mut self) -> Res<bool> {
        let troops = wobble(if self.heroes.is_empty() { top_corner() } else { self.heroes_from }, 0.0, false);
        let over = geo::whole(geo::between(self.heroes_from, geo::f(BASE_MIDDLE), 0.45));
        let core = geo::whole(self.core);
        let place = move |name: &str| if LATE.contains(&name) || WAY.contains(&name) { over } else { core };
        let troops = if geo::is_free(troops) { troops } else { midpoint(self.f.front.side) };
        self.f.play_hidden(&self.bar, troops, &place)
    }

    // ---- the end ----

    /// Wait for one star and the wanted damage, then leave.
    fn finish(&mut self, cfg: &Config) -> Res<()> {
        let wanted = match cfg.int("LOOTMAX_TARGET_DAMAGE") { n if n > 0 => n, _ => 50 } + if self.loose { fastrand::i64(0..=6) } else { 0 };
        let patience = if self.loose { uniform(18.0, 28.0, true) } else { 22.0 };
        say!("[LOOTMAX] ending at {wanted}% with 1 star");
        let start = self.f.b.now();
        let (mut last, mut changed) = (None, start);
        while self.f.b.now() - start < 170.0 {
            self.pause(1.0, 2.2)?;
            self.f.b.only_pause()?;
            let shot = self.f.see()?;
            if self.f.b.vision.is_battle_end(&shot) {
                say!("[LOOTMAX] battle over on its own");
                return Ok(());
            }
            if self.f.claim_reward()? {
                self.f.play_bar("from the reward")?; // it can be troops
                continue;
            }
            self.f.cast_due(None)?;
            if !finish::is_live(self.f.b, &shot) {
                if self.f.b.vision.is_home(&shot) {
                    return Ok(());
                }
                continue;
            }
            let (damage, stars) = (finish::damage(&self.f.b.vision, &shot), finish::stars(&self.f.b.vision, &shot));
            if damage != last {
                (last, changed) = (damage, self.f.b.now());
            }
            let Some(d) = damage else { continue };
            if d >= wanted && stars >= 1 {
                self.pause(0.4, 3.0)?;
                return finish::end(self.f, &format!("{d}% and {stars} star(s): loot taken")).map(|_| ());
            }
            if d >= 40 && self.f.b.now() - changed > patience {
                return finish::end(self.f, &format!("damage stuck at {d}% for {patience:.0} s")).map(|_| ());
            }
        }
        say!("[LOOTMAX] time limit reached, leaving the battle to finish");
        Ok(())
    }
}
