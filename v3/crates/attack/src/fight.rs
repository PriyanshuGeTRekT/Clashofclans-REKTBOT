//! One battle: what is known about the base and the bar, and the steps every strategy is made of.
use crate::bar::{self, Bar, Card, Hero, Kind, Look, NEAR_HERO};
use crate::geometry::{self as geo, Side, BASE_MIDDLE, SIDES};
use crate::redline::{self, RedLine};
use core3::{points, say, Bot, Frame, Pt, Res};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// a screenshot this old is still what the screen shows when nothing was tapped
const FRESH: f64 = 0.4;
/// a full look at the bar while the battle runs
const SCAN: f64 = 18.0;
/// a card may be added later: after this time the end of the bar is looked for again
const BAR_END_KEPT: f64 = 15.0;
pub const MAX_PAGES: usize = 4;
/// on a hero's card, clear of the Warden's button for ground and air
const ABILITY_Y: i32 = 790;
const ABILITY_GAP: f64 = 6.0;
const ABILITY_TAPS: u32 = 12;

/// Where the army attacks.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    pub townhall: Pt,
    pub side: Side,
    pub centre: Pt,
}

pub struct Fight<'a> {
    pub b: &'a Bot,
    pub front: Front,
    /// the Town Hall, when it was recognised
    pub found: Option<Pt>,
    /// the base as it was scouted, before the first drop
    pub first: Rc<Frame>,
    /// the first troops went in
    pub began: Option<f64>,
    pub(crate) small: Option<bool>,
    pub(crate) spells: crate::spells::Queue,
    /// cards that take no drop any more
    pub(crate) dead: HashSet<String>,
    pub(crate) fails: HashMap<String, u32>,
    shot: Option<(Rc<Frame>, f64)>,
    red: Option<Option<RedLine>>,
    pub(crate) page: usize,
    /// the last page seen, and one that proved to be the last until a time
    furthest: usize,
    bar_end: Option<(usize, f64)>,
    /// when it was looked last whether the battle is over, and whether it is
    glanced: f64,
    over: bool,
    last_scan: f64,
    /// page and place of heroes seen on the map: a card that flashes red while its hero is hit looks like nothing known
    fighting: Vec<(usize, i32)>,
    /// per hero: last tap and number of taps
    heroes: HashMap<i32, (f64, u32)>,
}

pub fn reward_open(b: &Bot, f: &Frame) -> bool {
    b.vision.any(f, &["pick_battle_reward", "pick_end_battle_reward"], points::PICK_BATTLE_REWARD_THRESHOLD, points::PICK_BATTLE_REWARD_REGION)
}

const GLANCE: f64 = 4.0;

impl<'a> Fight<'a> {
    /// `found`: the Town Hall. When it was not recognised the middle of the base stands in for it.
    pub fn new(b: &'a Bot, first: Frame, found: Option<Pt>) -> Fight<'a> {
        let townhall = found.unwrap_or(NO_TOWNHALL);
        let side = SIDES[geo::nearest_side(townhall, &SIDES)];
        let first = Rc::new(first);
        Fight {
            b, front: Front { townhall, side, centre: geo::nearest(townhall, side, 160.0) }, found, shot: Some((first.clone(), b.now())), first,
            began: None, small: None, spells: Default::default(), dead: Default::default(), fails: Default::default(), red: None,
            page: 0, furthest: 0, bar_end: None, last_scan: 0.0, fighting: vec![], heroes: Default::default(),
            glanced: b.now(), over: false,
        }
    }

    // ---- the screen ----

    /// What the screen shows. A new screenshot only when something was tapped or time has passed.
    pub fn see(&mut self) -> Res<Rc<Frame>> {
        if let Some((f, at)) = &self.shot {
            if self.b.now() - at < FRESH {
                return Ok(f.clone());
            }
        }
        let f = Rc::new(self.b.grab()?);
        self.shot = Some((f.clone(), self.b.now()));
        Ok(f)
    }

    /// Use a screenshot taken a moment ago.
    pub fn seen(&mut self, f: &Rc<Frame>) {
        self.shot = Some((f.clone(), self.b.now()));
    }

    pub fn touched(&mut self) {
        self.shot = None;
    }

    /// The battle runs and no window for choosing a reward lies over it: a tap meant for the map would pick one.
    pub fn ready(&mut self) -> Res<bool> {
        let f = self.see()?;
        Ok(self.b.vision.is_battle(&f) && !reward_open(self.b, &f))
    }

    pub fn read(&mut self) -> Res<Bar> {
        let f = self.see()?;
        let mut bar = Bar::read(&self.b.vision, &f, &mut self.small);
        let page = self.page;
        for (x, _) in Look::new(&f).heroes_out() {
            if !self.fighting.iter().any(|h| h.0 == page && (h.1 - x).abs() < NEAR_HERO) {
                self.fighting.push((page, x));
            }
        }
        bar.cards.retain(|c| c.known() || c.kind != Kind::Troop || !self.fighting.iter().any(|h| h.0 == page && (h.1 - c.x).abs() < NEAR_HERO));
        Ok(bar)
    }

    pub fn is_small(&self) -> bool {
        self.small == Some(true)
    }

    pub fn count(&mut self, at: Pt) -> Res<i64> {
        let f = self.see()?;
        Ok(bar::count(&self.b.vision, &f, at, self.is_small()).unwrap_or(0).max(0))
    }

    /// Troops left on a card. Its frame proves that it is there even when the number can't be read.
    pub fn left_on(&mut self, at: Pt) -> Res<i64> {
        let f = self.see()?;
        match Look::new(&f).slots().iter().find(|s| (s.x - at.0).abs() < 48) {
            Some(s) if s.kind == Kind::Troop => Ok(bar::stack(&self.b.vision, &f, s, self.is_small())),
            Some(_) => Ok(0),
            None => self.count(at),
        }
    }

    /// The border as it was drawn while scouting.
    pub fn red_line(&mut self) -> Option<&RedLine> {
        self.red.get_or_insert_with(|| redline::detect(&self.first)).as_ref()
    }

    /// Is the battle over already? Looks every few seconds: a tap after that lands on the end screen or in the village.
    pub fn over(&mut self) -> Res<bool> {
        if !self.over && self.b.now() - self.glanced >= GLANCE {
            let f = self.see()?;
            self.glanced = self.b.now();
            let v = &self.b.vision;
            self.over = v.is_battle_end(&f) || (!v.is_battle(&f) && v.is_home(&f));
            if self.over {
                say!("[BATTLE] The battle is over already, nothing more goes in");
            }
        }
        Ok(self.over)
    }

    // ---- fingers ----

    pub fn tap(&mut self, at: Pt) -> Res<()> {
        self.touched();
        self.b.tap(at)
    }

    pub fn tap_exact(&mut self, at: Pt) -> Res<()> {
        self.touched();
        self.b.tap_exact(at)
    }

    /// Choose a card, then drop on all these places in one go.
    pub fn drop(&mut self, card: Pt, at: &[Pt]) -> Res<()> {
        if at.is_empty() {
            return Ok(());
        }
        self.tap(card)?;
        self.b.wait(0.05)?;
        self.b.tap_many(at)
    }

    /// Taps with a pause after each. The device keeps the pauses itself, so the pace does not depend on this computer;
    /// it gets about two seconds at a time, so a stop still works.
    pub fn tap_timed(&mut self, taps: &[(Pt, f64)]) -> Res<()> {
        self.touched();
        let mut rest = taps;
        while !rest.is_empty() {
            self.b.wait(0.0)?;
            if self.over()? {
                return Ok(());
            }
            self.touched();
            let (mut command, mut n, mut time) = (String::new(), 0, 0.0);
            while n < rest.len() && n < 12 && time < 2.0 {
                let (at, pause) = rest[n];
                if n > 0 {
                    command += " ; ";
                }
                command += &format!("input tap {} {}", at.0, at.1);
                n += 1;
                time += pause.max(0.08);
                // a tap takes this long by itself
                if pause >= 0.04 && pause < 1.0 && n < rest.len() {
                    command += &format!(" ; sleep {pause:.2}");
                } else if pause >= 0.04 {
                    break;
                }
            }
            self.b.dev.input(&command)?;
            let after = rest[n - 1].1;
            if after >= 0.04 && (after >= 1.0 || n == rest.len()) {
                self.b.wait(after)?;
            }
            rest = &rest[n..];
        }
        Ok(())
    }

    // ---- pages of the bar: with 13 or more cards it scrolls ----

    /// One swipe; how far the cards moved, 0 at the end of the bar.
    fn scroll(&mut self, back: bool) -> Res<bool> {
        let strip = |f: &Frame| f.grey().crop((0, 740, 1600, 890));
        let before = strip(&*self.see()?);
        self.touched();
        self.b.swipe(if back { (400, 812, 1300, 812, 600) } else { (1200, 812, 600, 812, 600) })?;
        self.b.wait(0.9)?;
        Ok(moved(&before, &strip(&*self.see()?)))
    }

    /// Show a page, 0 is the start. False when the bar ends before it.
    pub fn go(&mut self, target: usize) -> Res<bool> {
        if target < self.page {
            // swipe until it stops: the start is certain then, a counted page is not after a window covered the bar
            for _ in 0..6 {
                if !self.scroll(true)? {
                    break;
                }
            }
            self.page = 0;
        }
        while self.page < target {
            if self.bar_end.is_some_and(|(p, until)| p == self.page && self.b.now() < until) {
                return Ok(false);
            }
            if !self.scroll(false)? {
                // with a page further right seen before, the swipe was lost
                if self.page >= self.furthest {
                    self.bar_end = Some((self.page, self.b.now() + BAR_END_KEPT));
                }
                return Ok(false);
            }
            self.page += 1;
            self.furthest = self.furthest.max(self.page);
        }
        Ok(true)
    }

    // ---- rewards ----

    /// Pick the reward when the game offers one during the battle. It can add a card at the start of the bar.
    pub fn claim_reward(&mut self) -> Res<bool> {
        let f = self.see()?;
        let open = |key| self.b.vision.find(&f, key, points::PICK_BATTLE_REWARD_THRESHOLD, points::PICK_BATTLE_REWARD_REGION).is_some();
        let at = if open("pick_battle_reward") {
            points::PICK_BATTLE_REWARD_TAP
        } else if open("pick_end_battle_reward") {
            points::PICK_END_BATTLE_REWARD_TAP
        } else {
            return Ok(false);
        };
        say!("[BATTLE] Claiming In-Battle rewards");
        self.b.wait(2.0)?;
        self.bar_end = None;
        // the reward can move every card
        self.fighting.clear();
        self.tap(at)?;
        self.b.wait(3.0)?;
        Ok(true)
    }

    /// Between two steps of a strategy: pick a waiting reward, and move the known cards along when it added one.
    pub fn reward_between(&mut self, bar: &mut Bar) -> Res<bool> {
        if !self.claim_reward()? {
            return Ok(false);
        }
        let now = self.read()?;
        let by = now.moved_since(bar);
        self.spells.move_cards(by);
        for c in &mut bar.cards {
            c.x += by;
            if let Some(n) = now.cards.iter().filter(|n| c.known() && n.name == c.name && (n.x - c.x).abs() < 60).min_by_key(|n| (n.x - c.x).abs()) {
                (c.x, c.y) = n.at();
            }
        }
        Ok(true)
    }

    // ---- while the army fights ----

    /// The troops are in: from now on the spells count their time. `ago`: they went in that long ago.
    pub fn started(&mut self, ago: f64) {
        self.began.get_or_insert(self.b.now() - ago);
    }

    /// Wait between two steps of an attack; spells that come due are cast meanwhile, one at a time.
    pub fn pause(&mut self, seconds: f64) -> Res<()> {
        let end = self.b.now() + seconds;
        loop {
            self.cast_due(Some(1))?;
            let left = end - self.b.now();
            if left <= 0.0 {
                return Ok(());
            }
            self.b.wait(left.min(0.4))?;
        }
    }

    /// A hero's card is in colour while the ability can be used; some can be used again and again.
    fn use_abilities(&mut self) -> Res<()> {
        if !self.b.cfg().on("HERO_ABILITY_AGAIN") {
            return Ok(());
        }
        let f = self.see()?;
        let mut tapped = false;
        for x in Look::new(&f).ready_heroes() {
            let now = self.b.now();
            // told apart by their place. One seen ready for the first time gets a moment to reach the fight
            let h = self.heroes.entry(x / 60).or_insert((now, 0));
            if now - h.0 < ABILITY_GAP || h.1 >= ABILITY_TAPS {
                continue;
            }
            *h = (now, h.1 + 1);
            self.tap((x, ABILITY_Y))?;
            self.b.wait(0.2)?;
            tapped = true;
        }
        if tapped {
            say!("[CARDS] hero ability ready, using it");
        }
        Ok(())
    }

    /// Every round of the wait for the end: due spells, abilities, and cards that turned up since.
    pub fn round(&mut self) -> Res<()> {
        self.cast_due(None)?;
        if !self.ready()? {
            return Ok(());
        }
        let f = self.see()?;
        self.use_abilities()?;
        let since = self.b.now() - self.last_scan;
        if since < 4.0 {
            return Ok(());
        }
        let waiting: Vec<String> = Look::new(&f).slots().iter().filter(|s| matches!(s.kind, Kind::Troop | Kind::Hero))
            .map(|s| format!("{}@{}", if s.kind == Kind::Hero { "hero" } else { "troop" }, s.x)).collect();
        if !waiting.is_empty() {
            say!("[CARDS] Rechecking visible cards: {}", waiting.join(", "));
        }
        if !waiting.is_empty() || since >= SCAN {
            self.play_bar("that appeared during the battle")?;
        }
        Ok(())
    }

    /// Everything still in the bar, all its pages: troops, siege machine and heroes go in, spells get their moment.
    pub fn play_bar(&mut self, label: &str) -> Res<bool> {
        if !self.ready()? {
            return Ok(false);
        }
        let mut did = false;
        for page in 0..=MAX_PAGES {
            if !self.go(page)? {
                break;
            }
            if page == 0 {
                self.cast_due(None)?;
            }
            if !self.b.vision.is_battle(&*self.see()?) {
                break;
            }
            if !self.play_page(page, label, &mut did)? || (did && reward_open(self.b, &*self.see()?)) {
                break;
            }
        }
        self.go(0)?;
        self.last_scan = self.b.now();
        Ok(did)
    }

    /// False when a window or the end came in between: the next look does the rest.
    fn play_page(&mut self, page: usize, label: &str, did: &mut bool) -> Res<bool> {
        let f = self.see()?;
        let bar = self.read()?;
        let look = Look::new(&f);
        let alive = |s: &Self, c: &Card| !s.dead.contains(&dead_key(page, c));
        if let Some(c) = bar.siege().filter(|c| alive(self, c)) {
            match self.drop_siege(c)? {
                Some(placed) => {
                    *did |= placed;
                    self.dead.insert(dead_key(page, c));
                }
                None => return Ok(false),
            }
        }
        self.plan_page(&f, &bar, page);
        let (mut troops, slots) = (vec![], look.slots());
        for c in bar.of(Kind::Troop).filter(|c| alive(self, c)) {
            let n = match slots.iter().find(|s| (s.x - c.x).abs() < 48) {
                Some(s) if s.kind == Kind::Troop => c.n().max(1),
                Some(_) => 0,
                None => c.n(),
            };
            if n > 0 {
                troops.push((c.clone(), n));
            }
        }
        if !troops.is_empty() {
            self.drop_troops(troops, label, page)?;
            *did = true;
        }
        let point = geo::free_near(geo::nearest(self.front.townhall, self.front.side, 0.0), 0);
        for c in bar.of(Kind::Hero).filter(|c| look.hero_waits(c.at())) {
            if !self.b.vision.is_battle(&*self.see()?) {
                break;
            }
            say!("[DEPLOY] {} was still in the bar - dropping it", c.title());
            *did |= self.drop_hero(c, point)?;
        }
        Ok(true)
    }

    /// The abilities of these heroes, where they are ready.
    pub fn use_heroes(&mut self, heroes: &[Card]) -> Res<()> {
        for h in heroes {
            if !self.ready()? {
                return Ok(());
            }
            // the small cards show nothing that can be told apart
            if self.is_small() || Look::new(&*self.see()?).hero(h.x) == Some(Hero::Ready) {
                self.tap(h.at())?;
                self.b.wait(0.05)?;
            }
        }
        Ok(())
    }

    /// Seconds between the last hero and the first abilities: the user's own value when that is set.
    pub fn ability_delay(&self, usual: f64) -> f64 {
        let c = self.b.cfg();
        if c.on("HERO_TAP_DELAY_ENABLED") { c.int("HERO_TAP_DELAY_SECONDS").clamp(1, 15) as f64 } else { usual }
    }
}

/// A card that took no drop: by its name, or by its place when it has none.
pub(crate) fn dead_key(page: usize, c: &Card) -> String {
    if c.known() { c.name.clone() } else { format!("@{page}:{}", c.x / 40) }
}

/// Did the bar move between these two strips of it?
fn moved(before: &core3::Img, after: &core3::Img) -> bool {
    let diff = before.d.iter().zip(&after.d).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f64 / before.d.len().max(1) as f64;
    if diff < 1.5 || diff > 25.0 {
        return diff > 25.0; // a big jump confuses the measuring below, but then the strip differs everywhere
    }
    let ((dx, _), sure) = imgproc::phase_shift(before, after);
    dx.abs() >= 40.0 && sure >= 0.2
}

/// Stands in for a Town Hall that is not recognised.
pub const NO_TOWNHALL: Pt = (BASE_MIDDLE.0 - 9, BASE_MIDDLE.1 - 1);
