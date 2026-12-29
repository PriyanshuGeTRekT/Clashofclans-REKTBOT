//! Getting cards onto the map. The game ignores a tap inside the red line without a word, so every drop is checked on the
//! next screenshot and tried again elsewhere.
use crate::bar::{self, Bar, Card, Kind, Look};
use crate::fight::{reward_open, Fight, MAX_PAGES};
use crate::geometry::{self as geo, Side, BASE_MIDDLE, EDGES, SIDES};
use crate::roles::{role, Role};
use core3::{say, Pt, Res};

/// more at once than this is a misread number
const MOST: i64 = 40;
/// a place this close to the Town Hall comes from a misread red line
const TOWNHALL_CLEAR: f64 = 140.0;

pub fn midpoint(s: Side) -> Pt {
    geo::whole(geo::middle(s))
}

impl Fight<'_> {
    /// The other two sides, each with the place nearest to the Town Hall.
    fn others(&self, side: Side, margin: f64) -> Vec<(Side, Pt)> {
        SIDES.iter().filter(|s| **s != side).map(|s| (*s, geo::nearest(self.front.townhall, *s, margin))).collect()
    }

    /// Places on the red line as it was seen while scouting, `width` px round the point of a side.
    pub fn red_row(&mut self, side: Side, centre: Pt, width: f64, n: usize) -> Vec<Pt> {
        let townhall = geo::f(self.front.townhall);
        let Some(line) = self.red_line() else { return vec![] };
        let mid = geo::middle(side);
        let e = (0..4).min_by(|&a, &b| geo::dist(geo::middle(EDGES[a]), mid).total_cmp(&geo::dist(geo::middle(EDGES[b]), mid))).unwrap_or(0);
        let (a, b) = EDGES[e];
        let len = geo::dist(a, b).max(1.0);
        let at = ((centre.0 as f64 - a.0) * (b.0 - a.0) + (centre.1 as f64 - a.1) * (b.1 - a.1)) / (len * len);
        let span = if n > 1 { width / len } else { 0.0 };
        let some: Vec<Pt> = (0..n).map(|i| {
            let t = at - span / 2.0 + span * i as f64 / (n.max(2) - 1) as f64;
            geo::whole(line.at(e, t.clamp(0.0, 1.0)))
        }).filter(|p| geo::is_free(*p) && geo::dist(geo::f(*p), townhall) >= TOWNHALL_CLEAR).collect();
        some.iter().cycle().take(if some.is_empty() { 0 } else { n }).copied().collect()
    }

    /// Drop troop cards by their role. One that stays full on every side is left alone after the second time.
    pub fn drop_troops(&mut self, mut cards: Vec<(Card, i64)>, label: &str, page: usize) -> Res<usize> {
        cards.sort_by_key(|c| role(&c.0.name));
        let mut played = 0;
        for i in 0..cards.len() {
            let (card, n) = cards[i].clone();
            if page == 0 && played > 0 {
                self.cast_due(Some(1))?;
            }
            if !self.ready()? {
                return Ok(played);
            }
            let role = role(&card.name);
            say!("[DEPLOY] {n}x {} ({}) {label}", card.title(), role.title());
            let Some((left, taps)) = self.drop_everywhere(&card, n, role)? else { return Ok(played + 1) };
            played += taps;
            let key = crate::fight::dead_key(page, &card);
            if left >= n {
                let fails = self.fails.entry(format!("troop:{key}")).or_default();
                *fails += 1;
                if *fails >= 2 {
                    say!("[DEPLOY] {} is not accepted on any side, leaving it", card.title());
                    self.dead.insert(key);
                }
            }
            if cards.get(i + 1).map_or(true, |c| crate::roles::role(&c.0.name) != role) {
                self.b.wait(role.lead())?;
            }
        }
        Ok(played)
    }

    /// The usual place, the red line there, then the other sides, until the card is empty. (left, taps); None when the
    /// battle is over or a window opened.
    fn drop_everywhere(&mut self, card: &Card, n: i64, role: Role) -> Res<Option<(i64, usize)>> {
        let side = self.front.side;
        let spot = if role == Role::WallBreaker { geo::nearest(self.front.townhall, side, 40.0) } else { self.front.centre };
        let mut places = vec![(side, spot, false), (side, spot, true)];
        places.extend(self.others(side, 160.0).into_iter().map(|(s, c)| (s, c, false)));
        let (mut left, mut taps) = (n, 0);
        for (s, c, on_line) in places {
            let many = left.clamp(1, MOST) as usize;
            let points = if on_line { self.red_row(s, c, role.width(), many) } else { geo::free_row(s, c, role.width(), many) };
            if points.is_empty() {
                continue;
            }
            self.drop(card.at(), &points)?;
            taps += points.len();
            self.b.wait(0.5)?;
            if !self.ready()? {
                return Ok(None);
            }
            let before = left;
            left = self.left_on(card.at())?;
            if left < before {
                self.fails.remove(&format!("troop:{}", crate::fight::dead_key(self.page, card)));
            }
            if left == 0 {
                break;
            }
            say!("[DEPLOY] {left} still visible, trying another drop point");
        }
        Ok(Some((left, taps)))
    }

    /// Right after a line of troops: whatever the game refused goes in again. First the same line (a tap got lost), then
    /// the red line when the base reaches over the edge, a little further out, and the other sides.
    pub fn drop_missing(&mut self, cards: &[Card], side: Side, centre: Pt, width: f64) -> Res<()> {
        let out = geo::further_out(side, 30.0);
        let mut plans = vec![("again on the same line", side, centre), ("on the red line of this side", side, centre),
            ("a little further out", out, geo::nearest(centre, out, width / 2.0))];
        plans.extend(self.others(side, width / 2.0).into_iter().map(|(s, c)| ("on another side", s, c)));
        for (i, (label, s, c)) in plans.into_iter().enumerate() {
            let left = self.unused(cards)?;
            if left.is_empty() {
                return Ok(());
            }
            say!("[DEPLOY] Not deployed yet: {} - dropping {label}", left.iter().map(|(c, n)| format!("{n} {}", c.title())).collect::<Vec<_>>().join(", "));
            for (card, n) in left {
                let points = if i == 1 { self.red_row(s, c, width, n as usize) } else { geo::free_row(s, c, width, n as usize) };
                self.drop(card.at(), &points)?;
            }
            self.b.wait(0.25)?;
        }
        let left = self.unused(cards)?;
        if !left.is_empty() {
            say!("[DEPLOY] Still not deployed after every try: {}", left.iter().map(|c| c.0.title()).collect::<Vec<_>>().join(", "));
        }
        Ok(())
    }

    fn unused(&mut self, cards: &[Card]) -> Res<Vec<(Card, i64)>> {
        let mut out = vec![];
        for c in cards {
            let n = self.count(c.at())?;
            if n > 0 {
                out.push((c.clone(), n));
            }
        }
        Ok(out)
    }

    // ---- heroes ----

    /// Drop a hero and see that he went in. His card is only tapped again while he is still in the bar: a tap on it
    /// afterwards uses his ability.
    pub fn drop_hero(&mut self, hero: &Card, first: Pt) -> Res<bool> {
        for point in std::iter::once(first).chain(SIDES.map(midpoint)) {
            if !self.ready()? {
                return Ok(false);
            }
            let f = self.see()?;
            let look = Look::new(&f);
            if look.hero(hero.x).is_some() {
                return Ok(true);
            }
            if !look.slots().iter().any(|s| s.kind == Kind::Hero && (s.x - hero.x).abs() < 45) {
                let there = !hero.name.starts_with("hero_unknown") && look.hero_waits(hero.at())
                    && bar::near(&self.b.vision, &f, &hero.name, hero.x, self.is_small()).is_some_and(|p| (p.0 - hero.x).abs() <= 45);
                if !there {
                    return Ok(false);
                }
            }
            if !geo::is_free(point) {
                continue;
            }
            self.tap(hero.at())?;
            self.b.wait(0.16)?;
            self.tap_exact(point)?;
            self.b.wait(0.48)?;
            if Look::new(&*self.see()?).hero(hero.x).is_some() {
                say!("[DEPLOY] {} deployment confirmed", hero.title());
                return Ok(true);
            }
        }
        say!("[DEPLOY] {} unconfirmed, checking again on the next scan", hero.title());
        Ok(false)
    }

    // ---- siege machine ----

    /// Machines that break in go in line with the Town Hall, those that stay behind on the far end of the side.
    fn siege_place(&self, name: &str, usual: Pt) -> Pt {
        let (side, th) = (self.front.side, self.front.townhall);
        let p = match name {
            "siege_blimp" | "siege_wrecker" | "siege_loglauncher" | "siege_launcher" => geo::nearest(th, side, 40.0),
            "siege_barracks" | "siege_flame" => {
                let (a, b) = (geo::nearest(geo::whole(side.0), side, 90.0), geo::nearest(geo::whole(side.1), side, 90.0));
                if geo::dist(geo::f(b), geo::f(usual)) > geo::dist(geo::f(a), geo::f(usual)) { b } else { a }
            }
            _ => usual,
        };
        if geo::is_free(p) { p } else { usual }
    }

    /// Drop the siege machine and check it, at most `tries` places. None: the battle ended or a window opened, so it is
    /// worth another go later.
    pub fn place_siege(&mut self, card: &Card, usual: Pt, tries: usize) -> Res<Option<bool>> {
        let first = self.siege_place(&card.name, usual);
        let away = |by: f64| geo::whole((BASE_MIDDLE.0 as f64 + (first.0 - BASE_MIDDLE.0) as f64 * by, BASE_MIDDLE.1 as f64 + (first.1 - BASE_MIDDLE.1) as f64 * by));
        let places = [first, away(1.06), away(1.12)].into_iter().chain(SIDES.map(midpoint)).filter(|p| geo::is_free(*p)).take(tries);
        let (mut x, mut tried, mut chosen) = (card.x, 0, false);
        let page = self.page;
        for p in places {
            if tried > 0 && self.cast_due(Some(1))? {
                if !self.go(page)? {
                    return Ok(None); // casting shows the start of the bar
                }
                chosen = false; // the spells don't wait for a machine that is refused, but they take the choice away
            }
            if !self.ready()? {
                return Ok(None);
            }
            // never tap a machine that is out: that uses its ability
            if Look::new(&*self.see()?).siege_is_out(x) {
                return Ok(Some(true));
            }
            // a refused card stays chosen
            if !chosen || tried == 3 {
                if tried > 0 {
                    self.touched();
                    self.b.wait(0.5)?;
                    let f = self.see()?;
                    if Look::new(&f).siege_is_out(x) {
                        return Ok(Some(true));
                    }
                    if let Some(at) = bar::near(&self.b.vision, &f, &card.name, x, self.is_small()).filter(|a| (a.0 - x).abs() > 60) {
                        x = at.0;
                    }
                }
                self.tap((x, card.y))?;
                self.b.wait(0.15)?;
                chosen = true;
            }
            tried += 1;
            self.tap(p)?;
            self.b.wait(0.6)?;
            if Look::new(&*self.see()?).siege_is_out(x) {
                if tried > 1 {
                    say!("[DEPLOY] Siege machine placed on try {tried} at {p:?}");
                }
                return Ok(Some(true));
            }
        }
        say!("[DEPLOY] The siege machine was refused at {tried} spot(s)");
        Ok(Some(false))
    }

    /// The machine that is still in the bar.
    pub fn drop_siege(&mut self, card: &Card) -> Res<Option<bool>> {
        if Look::new(&*self.see()?).siege_is_out(card.x) {
            return Ok(Some(false));
        }
        let usual = geo::free_near(geo::nearest(self.front.townhall, self.front.side, 0.0), 0);
        say!("[DEPLOY] {} (siege machine) goes in", card.title());
        self.place_siege(card, usual, 6)
    }

    // ---- whole army ----

    /// The troops a strategy is made for are not there: the army that is goes in by its roles.
    pub fn open_with_what_is_there(&mut self, expected: &str) -> Res<()> {
        say!("[ATTACK] No usable {expected} stack. Deploying the visible army by role.");
        if !self.ready()? {
            return Ok(());
        }
        let bar = self.read()?;
        let mut army = vec![];
        for c in bar.of(Kind::Troop) {
            let n = self.left_on(c.at())?;
            if n > 0 {
                army.push((c.clone(), n));
            }
        }
        self.started(0.0);
        if !army.is_empty() {
            self.drop_troops(army, "in adaptive opening", 0)?;
        }
        self.play_bar("after adaptive opening")?;
        let heroes: Vec<Card> = bar.of(Kind::Hero).cloned().collect();
        if !heroes.is_empty() {
            self.pause(self.ability_delay(0.5))?;
            self.use_heroes(&heroes)?;
        }
        Ok(())
    }

    /// Everything beyond the right end of the bar goes in at once: troops at `troops`, spells where `spell` says.
    /// False when a reward window came in between.
    pub fn play_hidden(&mut self, seen: &Bar, troops: Pt, spell: &dyn Fn(&str) -> Pt) -> Res<bool> {
        let mut known: Vec<String> = seen.cards.iter().map(|c| c.name.clone()).filter(|n| !n.is_empty()).collect();
        let second = self.others(self.front.side, 160.0).first().map_or(troops, |o| o.1);
        let mut whole = true;
        for page in 1..=MAX_PAGES {
            if !self.go(page)? {
                break;
            }
            let bar = self.read()?;
            for c in bar.cards.iter().filter(|c| !matches!(c.kind, Kind::Siege) && (!c.known() || !known.contains(&c.name))) {
                if c.n() == 0 && !c.known() {
                    continue;
                }
                say!("[LOOTMAX] {}x {} from beyond the end of the bar", c.n().max(1), c.title());
                let (places, most) = if c.kind == Kind::Spell { ([spell(&c.name), troops], 11) } else { ([troops, second], 12) };
                whole &= self.play_at(c, places, most)?;
                if reward_open(self.b, &*self.see()?) {
                    say!("[LOOTMAX] A reward window covered the battle: the rest is played after it");
                    return Ok(false);
                }
            }
            known.extend(bar.cards.iter().map(|c| c.name.clone()).filter(|n| !n.is_empty()));
        }
        self.go(0)?;
        Ok(whole)
    }

    fn play_at(&mut self, card: &Card, places: [Pt; 2], most: i64) -> Res<bool> {
        let mut n = card.n().clamp(1, most);
        for p in places {
            if reward_open(self.b, &*self.see()?) {
                return Ok(false);
            }
            self.tap(card.at())?;
            self.b.wait(0.25)?;
            self.tap_timed(&vec![(p, 0.2); n as usize])?;
            self.b.wait(0.4)?;
            n = self.count(card.at())?.min(most);
            if n == 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
