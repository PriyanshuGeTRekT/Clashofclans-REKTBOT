//! Spells are planned when the troops go in and cast when they are due, on where the troops should be by then: they walk
//! from the edge to the Town Hall and on into the base. Several of one kind are spread over time and to both sides.
use crate::bar::{self, Bar, Card, Kind, Look};
use crate::fight::{Fight, MAX_PAGES};
use crate::geometry::{self as geo, BASE_MIDDLE, P};
use crate::roles::{spell_plan, Aim};
use core3::{say, Area, Frame, Img, Pt, Res};
use std::collections::HashMap;

/// how long the troops take to the Town Hall, roughly
const WALK: f64 = 24.0;
/// copies go to both sides of the way
const ASIDE: [f64; 5] = [0.0, 90.0, -90.0, 150.0, -150.0];

#[derive(Clone, Debug, PartialEq)]
struct Cast {
    key: String,
    name: String,
    /// page and place of a card without a picture
    card: Option<(usize, i32)>,
    due: f64,
    copy: usize,
}

#[derive(Default)]
pub struct Queue {
    waiting: Vec<Cast>,
    /// how many were planned and how many of those were cast, per spell
    planned: HashMap<String, i64>,
    cast: HashMap<String, i64>,
    /// page and place where a spell was last seen
    places: HashMap<String, (usize, i32)>,
    /// how a card without a picture looks, to find it again when the bar moved
    looks: HashMap<String, Img>,
    /// casts per place of a card whose number can't be read
    blind: HashMap<i32, u32>,
    picture_saved: bool,
}

impl Queue {
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// The cards of the first page moved.
    pub fn move_cards(&mut self, by: i32) {
        self.places.values_mut().filter(|p| p.0 == 0).for_each(|p| p.1 += by);
    }
}

/// Where a spell goes when cast `after` seconds behind the troops. `copy`: the how many-th of its kind.
pub fn target(name: &str, copy: usize, after: f64, centre: Pt, townhall: Pt) -> Pt {
    let plan = spell_plan(name);
    if plan.aim == Aim::Core {
        let (dx, dy) = [(0, 0), (35, 0), (-35, 0), (0, 30), (0, -30)][copy % 5];
        return geo::free_near((townhall.0 + dx, townhall.1 + dy), 0);
    }
    // with a Town Hall near the edge the army goes on to the middle, and so do the spells
    let (c, t, m) = (geo::f(centre), geo::f(townhall), geo::f(BASE_MIDDLE));
    let way: Vec<P> = if geo::dist(c, t) < 0.8 * geo::dist(c, m) { vec![c, t, m] } else { vec![c, t] };
    let length: f64 = way.windows(2).map(|w| geo::dist(w[0], w[1])).sum();
    let mut px = length * (after / WALK).clamp(0.05, 0.85);
    if plan.aim == Aim::Ahead {
        px += plan.depth.min((length - px) * 0.9);
    }
    for (i, w) in way.windows(2).enumerate() {
        let d = geo::dist(w[0], w[1]);
        if d > 0.0 && (px <= d || i + 2 == way.len()) {
            let p = geo::between(w[0], w[1], (px / d).min(1.0));
            return geo::free_near(geo::whole(geo::beside(p, w[0], w[1], ASIDE[copy % 5])), 0);
        }
        px -= d;
    }
    geo::free_near(townhall, 0)
}

fn title(name: &str) -> &str {
    name.trim_start_matches("spell_")
}

impl Fight<'_> {
    // ---- planning ----

    /// Plan a spell up to `count` copies in all. `first`: seconds after the troops, other than usual.
    pub fn plan_spell(&mut self, name: &str, count: i64, card: Option<(usize, i32)>, first: Option<f64>) {
        let key = card.map_or(name.to_string(), |c| format!("{name}@{}:{}", c.0, c.1));
        let already = self.spells.planned.get(&key).copied().unwrap_or(0);
        if count <= already {
            return;
        }
        let (plan, now) = (spell_plan(name), self.b.now());
        let start = now.max(self.began.unwrap_or(now) + first.unwrap_or(plan.first));
        for i in already..count {
            self.spells.waiting.push(Cast { key: key.clone(), name: name.into(), card, due: start + (i - already) as f64 * plan.gap, copy: i as usize });
        }
        self.spells.planned.insert(key, count);
        say!("[CARDS] {}x {} planned ({}, first in {} s)", count - already, title(name), aim_title(plan.aim), (start - now) as i64);
    }

    /// Copies on a card. One in colour whose number can't be read holds at least one; the next look finds the next.
    fn copies(&self, look: &Look, at: Pt, count: Option<i64>) -> i64 {
        let n = count.unwrap_or(0).max(0);
        if n > 0 || look.is_grey(at) || self.spells.blind.get(&(at.0 / 60)).is_some_and(|n| *n >= 12) { n } else { 1 }
    }

    /// Plan every spell of a page: what it still holds and what was cast already. `own`: copies a script casts itself,
    /// `extra`: when the ones beyond that come.
    pub fn plan_page_except(&mut self, f: &Frame, bar: &Bar, page: usize, own: &HashMap<String, i64>, extra: f64) {
        let look = Look::new(f);
        let mut sums: Vec<(String, i32, i64)> = vec![];
        for c in bar.of(Kind::Spell) {
            if self.dead.contains(&crate::fight::dead_key(page, c)) {
                continue;
            }
            let n = self.copies(&look, c.at(), c.count);
            let before = (!c.known()).then(|| self.same_place(bar, page, c.x)).flatten();
            let name = before.unwrap_or_else(|| c.name.clone());
            if let Some(s) = sums.iter_mut().find(|s| s.0 == name) {
                s.2 += n; // the army's own and the Clan Castle's
            } else if name != c.name {
                sums.push((name, c.x, n));
            } else if !c.known() {
                let key = format!("spell_unknown@{page}:{}", c.x);
                let before = self.spells.cast.get(&key).copied().unwrap_or(0);
                self.spells.looks.entry(key).or_insert_with(|| f.crop((c.x - 67, 740, c.x + 33, 890)));
                self.plan_spell("spell_unknown", n + before, Some((page, c.x)), None);
            } else {
                sums.push((c.name.clone(), c.x, n));
            }
        }
        for (name, x, n) in sums.into_iter().filter(|s| s.2 > 0) {
            self.spells.places.insert(name.clone(), (page, x));
            let (before, own) = (self.spells.cast.get(&name).copied().unwrap_or(0), own.get(&name).copied().unwrap_or(0));
            self.plan_spell(&name, n + before - own, None, (own > 0).then_some(extra));
        }
    }

    /// The card that is chosen has a white frame and may match no picture then: it is the spell that was there before.
    fn same_place(&self, bar: &Bar, page: usize, x: i32) -> Option<String> {
        self.spells.places.iter().filter(|(_, p)| p.0 == page && (p.1 - x).abs() < 45)
            .min_by_key(|(_, p)| (p.1 - x).abs()).map(|(n, _)| n.clone())
            .filter(|n| !bar.cards.iter().any(|c| c.name == *n))
    }

    pub fn plan_page(&mut self, f: &Frame, bar: &Bar, page: usize) {
        self.plan_page_except(f, bar, page, &HashMap::new(), 0.0);
    }

    /// Right after the main troops: the spells of a bar that was read before, without another look.
    pub fn plan_known(&mut self, bar: &Bar) {
        for c in bar.of(Kind::Spell).filter(|c| c.known() && c.n() > 0) {
            self.spells.places.entry(c.name.clone()).or_insert((0, c.x));
        }
        let names: Vec<String> = self.spells.places.keys().cloned().collect();
        for name in names {
            self.plan_spell(&name, bar.total(&name), None, None);
        }
    }

    // ---- casting ----

    /// Is a spell due, at least `late` seconds ago?
    pub fn overdue(&self, late: f64) -> bool {
        self.spells.waiting.iter().any(|c| c.due + late <= self.b.now())
    }

    /// Cast what is due, at most `limit` kinds: while the army goes in, spells and troops take turns. The bar shows its
    /// first page afterwards. Costs nothing when nothing is due.
    pub fn cast_due(&mut self, limit: Option<usize>) -> Res<bool> {
        if !self.overdue(0.0) || !self.ready()? {
            return Ok(false);
        }
        let (mut tries, mut done) = (HashMap::<String, u32>::new(), 0);
        while limit.map_or(true, |l| done < l) {
            let now = self.b.now();
            // twice at most: the second time for the copies on the other card of the same spell
            let mut due: Vec<Cast> = self.spells.waiting.iter().filter(|c| c.due <= now && tries.get(&c.key).copied().unwrap_or(0) < 2).cloned().collect();
            due.sort_by(|a, b| a.due.total_cmp(&b.due));
            let Some(key) = due.first().map(|c| c.key.clone()) else { break };
            due.retain(|c| c.key == key);
            *tries.entry(key.clone()).or_default() += 1;
            let Some((card, left)) = self.find_spell(&due[0])? else {
                self.missed(&key, &due[0].name);
                continue;
            };
            if !self.ready()? {
                // the taps would pick a reward: everything waits until that window is gone
                self.spells.waiting.iter_mut().for_each(|c| c.due = c.due.max(now + 1.0));
                break;
            }
            done += 1;
            self.cast(&due, card, left)?;
            if !self.ready()? {
                break;
            }
        }
        self.go(0)?;
        Ok(done > 0)
    }

    /// The card is used up or hidden for a moment: look again a few times before giving up.
    fn missed(&mut self, key: &str, name: &str) {
        let n = self.fails.entry(format!("miss:{key}")).or_default();
        *n += 1;
        if *n <= 3 {
            self.put_off(key, 3.0);
        } else {
            say!("[CARDS] {}: its card is not in the bar any more", title(name));
            self.give_up(key);
        }
    }

    fn put_off(&mut self, key: &str, by: f64) {
        let now = self.b.now();
        self.spells.waiting.iter_mut().filter(|c| c.key == key && c.due <= now).for_each(|c| c.due = now + by);
    }

    /// A later look at the bar may plan it again.
    fn give_up(&mut self, key: &str) {
        let before = self.spells.waiting.len();
        self.spells.waiting.retain(|c| c.key != key);
        if let Some(n) = self.spells.planned.get_mut(key) {
            *n = (*n - (before - self.spells.waiting.len()) as i64).max(0);
        }
    }

    fn cast(&mut self, due: &[Cast], card: Pt, before: i64) -> Res<()> {
        let (key, name) = (&due[0].key, &due[0].name);
        let after = |s: &Self| s.b.now() - s.began.unwrap_or(s.b.now());
        let (front, time) = (self.front, after(self));
        // no more than this card holds: the rest is on the other one
        let points: Vec<Pt> = due.iter().take(before.max(1) as usize).map(|c| target(name, c.copy, time, front.centre, front.townhall)).collect();
        let blind = self.count(card)? == 0;
        if blind {
            *self.spells.blind.entry(card.0 / 60).or_default() += 1;
        }
        self.tap(card)?;
        self.b.wait(0.25)?;
        for p in &points {
            self.tap_exact(*p)?;
            self.b.wait(0.25)?;
        }
        self.b.wait(0.35)?;
        let mut left = if blind { 0 } else { self.count(card)? };
        if left > before {
            left = (before - points.len() as i64).max(0); // a number never goes up: misread, so it was used
        }
        if left < before {
            let n = (before - left).max(1) as usize;
            let cast = &due[..n.min(due.len())];
            *self.spells.cast.entry(key.clone()).or_default() += cast.len() as i64;
            self.spells.waiting.retain(|c| !cast.contains(c));
            say!("[CARDS] {}x {} cast ({}) at {:?}, {:.0} s after the troops", cast.len(), title(name), aim_title(spell_plan(name).aim), points[0], after(self));
            return Ok(());
        }
        if !std::mem::replace(&mut self.spells.picture_saved, true) {
            let f = self.see()?;
            self.b.save_picture(&f, "spell_not_cast");
        }
        let fails = self.fails.entry(key.clone()).or_default();
        *fails += 1;
        if *fails <= 2 {
            say!("[CARDS] {} was not used ({before} -> {left}), trying again", title(name));
            self.put_off(key, 3.0);
        } else {
            say!("[CARDS] {} could not be cast, leaving it", title(name));
            self.give_up(key);
            self.dead.insert(due[0].card.map_or(name.clone(), |(page, x)| format!("@{page}:{}", x / 40)));
        }
        Ok(())
    }

    /// Show the page with a planned spell: its card and the copies on it.
    fn find_spell(&mut self, c: &Cast) -> Res<Option<(Pt, i64)>> {
        if let Some((page, x)) = c.card {
            return self.find_by_look(&c.key, page, x);
        }
        // where it was seen last: one picture to look for
        if let Some((page, x)) = self.spells.places.get(&c.name).copied() {
            if self.go(page)? {
                let f = self.see()?;
                if let Some(at) = bar::near(&self.b.vision, &f, &c.name, x, self.is_small()) {
                    let n = self.copies(&Look::new(&f), at, bar::count(&self.b.vision, &f, at, self.is_small()));
                    if n > 0 {
                        return Ok(Some((at, n)));
                    }
                }
            }
        }
        for page in 0..=MAX_PAGES {
            if !self.go(page)? {
                return Ok(None);
            }
            let (f, bar) = (self.see()?, self.read()?);
            let look = Look::new(&f);
            let here = self.spells.places.get(&c.name).filter(|p| p.0 == page).map(|p| p.1);
            let chosen = |x: &&Card| x.kind == Kind::Spell && !x.known() && here.is_some_and(|at| (at - x.x).abs() < 45);
            for card in bar.cards.iter().filter(|x| x.is(&c.name)).chain(bar.cards.iter().filter(chosen)) {
                let n = self.copies(&look, card.at(), card.count);
                if n > 0 {
                    self.spells.places.insert(c.name.clone(), (page, card.x));
                    return Ok(Some((card.at(), n)));
                }
            }
        }
        Ok(None)
    }

    fn find_by_look(&mut self, key: &str, page: usize, x: i32) -> Res<Option<(Pt, i64)>> {
        if !self.go(page)? {
            return Ok(None);
        }
        let f = self.see()?;
        let area: Area = (x - 277, 730, x + 243, 895);
        let mut at = (x, bar::ROW);
        if let Some(look) = self.spells.looks.get(key).filter(|l| !l.is_empty()) {
            match f.best(look, area).filter(|h| h.score >= 0.75) {
                Some(h) => at.0 = h.centre().0 + 17,
                None => return Ok(None),
            }
        }
        let n = self.copies(&Look::new(&f), at, bar::count(&self.b.vision, &f, at, self.is_small()));
        Ok((n > 0).then_some((at, n)))
    }
}

fn aim_title(a: Aim) -> &'static str {
    match a {
        Aim::Troops => "on the troops",
        Aim::Ahead => "ahead of the troops",
        Aim::Core => "on the Town Hall",
    }
}
