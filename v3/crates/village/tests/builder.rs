//! The Builder Base: there and back, battles, and what happens when something is in the way.
mod common;
use common::{block, bot_on};
use core3::device::Device;
use core3::testing::{home, near, plain, put, tapped};
use core3::{Bot, Halt, Img, Pt, Res};
use serde_json::json;
use std::sync::{Arc, Mutex};
use village::builder::{self, Visit};
use village::rotation::{self, Rotation};
use village::{timers, Bar};

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    Home,
    Base,
    Search,
    /// since when; every stage has a countdown, then the battle
    Battle(f64),
    End,
}

const BLUE: [u8; 3] = [220, 105, 48];
const CARD: i32 = 304;

struct State {
    now: f64,
    at: At,
    done: Vec<String>,
    boat: bool,
    /// a card that only goes in on the right side of the map
    stubborn: bool,
    waiting: bool,
    chosen: i32,
    dropped_at: Vec<Pt>,
    bonus: bool,
    frozen: bool,
    battles: usize,
    surrendered: bool,
    asking: bool,
}

struct World(Mutex<State>);

impl World {
    fn new() -> Arc<World> {
        Arc::new(World(Mutex::new(State {
            now: 1_800_000_000.0, at: At::Home, done: vec![], boat: true, stubborn: false, waiting: false, chosen: 0, dropped_at: vec![],
            bonus: false, frozen: false, battles: 0, surrendered: false, asking: false,
        })))
    }

    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
}

impl State {
    /// (stage, is it the countdown)
    fn stage(&self) -> Option<(i32, bool)> {
        let At::Battle(since) = self.at else { return None };
        let t = self.now - since;
        Some(if self.frozen { (1, false) } else { (1 + (t >= 60.0) as i32, t % 60.0 < 12.0) })
    }

    fn paint(&mut self) -> Img {
        if self.stage() == Some((2, false)) && matches!(self.at, At::Battle(t) if self.now - t > 110.0) {
            self.at = At::End;
        }
        let mut s = plain([60, 90, 70]);
        match self.at {
            At::Home => {
                s = home();
                put(&mut s, "magic_items", (1332, 833));
                if self.boat {
                    put(&mut s, "bb_boat_home", (560, 640));
                }
            }
            At::Base => {
                put(&mut s, "bb_battle_axes", (104, 800));
                put(&mut s, "bb_home", (1350, 400));
                if self.bonus {
                    put(&mut s, "bb_star_bonus_title", (800, 180));
                    put(&mut s, "bb_okay", (800, 700));
                }
            }
            At::Search => put(&mut s, "bb_find_now", (1190, 590)),
            At::Battle(_) => {
                put(&mut s, "bb_surrender_btn", (120, 660));
                if self.stage().is_some_and(|x| x.1) {
                    put(&mut s, "bb_battle_starts_label", (800, 32));
                }
                if !self.frozen {
                    // the damage goes on and on
                    let shade = 40 + (self.now * 5.0) as i64 % 10 * 20;
                    block(&mut s, (1330, 610, 1580, 690), [shade as u8; 3]);
                }
                if self.waiting {
                    block(&mut s, (CARD - 50, 735, CARD + 50, 835), BLUE);
                }
                if self.asking {
                    put(&mut s, "bb_okay", (970, 584));
                }
            }
            At::End => put(&mut s, "bb_return_home", (800, 760)),
        }
        s
    }

    fn tap(&mut self, at: Pt) {
        match self.at {
            At::Home if self.boat && near(at, (560, 640), 25) => self.at = At::Base,
            At::Base if self.bonus => self.bonus = !near(at, (800, 700), 40),
            At::Base if near(at, (104, 800), 40) => self.at = At::Search,
            At::Base if near(at, (1350, 400), 25) => self.at = At::Home,
            At::Search if near(at, (1190, 590), 60) => {
                self.at = At::Battle(self.now);
                (self.waiting, self.battles) = (self.stubborn, self.battles + 1);
            }
            At::Battle(_) if self.asking => {
                if near(at, (970, 584), 40) {
                    (self.asking, self.surrendered, self.at) = (false, true, At::End);
                }
            }
            At::Battle(_) if near(at, (120, 660), 40) => self.asking = true,
            At::Battle(_) if at.1 > 740 => self.chosen = at.0,
            At::Battle(_) => {
                self.dropped_at.push(at);
                if near((self.chosen, 0), (CARD, 0), 12) && at.0 > 1000 {
                    self.waiting = false;
                }
            }
            At::End if near(at, (800, 760), 50) => (self.at, self.bonus) = (At::Base, self.battles == 1),
            _ => {}
        }
    }
}

impl Device for World {
    fn screenshot(&self) -> Res<Img> {
        self.with(|s| {
            s.now += 0.05;
            Ok(s.paint())
        })
    }
    fn input(&self, commands: &str) -> Res<()> {
        self.with(|s| commands.split(" ; ").for_each(|c| {
            let c = c.trim_start_matches("input ");
            s.done.push(c.into());
            if let Some(at) = tapped(c) {
                s.tap(at);
            }
        }));
        Ok(())
    }
    fn shell(&self, command: &str) -> String {
        if command.starts_with("pidof") { "1234".into() } else { String::new() }
    }
    fn pinch(&self, _: [Pt; 2], _: [Pt; 2], _: i32) -> bool {
        true
    }
    fn drag(&self, _: Pt, _: Pt, _: f64) -> bool {
        true
    }
    fn now(&self) -> f64 {
        self.with(|s| s.now)
    }
    fn wait(&self, seconds: f64) {
        self.with(|s| s.now += seconds.max(0.001));
    }
}

fn start(w: &Arc<World>, account: &str, more: &[(&str, serde_json::Value)]) -> Bot {
    let mut s = vec![("BB_ATTACKS_ENABLED", json!(true)), ("BB_ATTACKS_PER_VISIT", json!(2)), ("BB_INTERVAL_MINUTES", json!(60))];
    s.extend_from_slice(more);
    let b = bot_on(w.clone(), &s);
    // every test its own account: the time of the next visit is kept in one file
    let cfg = b.cfg();
    b.set_account(Some(account));
    b.set_cfg((*cfg).clone());
    b
}

#[test]
fn a_visit_with_two_battles() {
    let w = World::new();
    let b = start(&w, "two", &[]);
    assert!(builder::due(&b));
    assert_eq!(builder::run(&b, None).ok(), Some(Visit::Played));
    w.with(|s| assert_eq!((s.at, s.battles, s.surrendered, s.bonus), (At::Home, 2, false, false)));
    assert_eq!(b.stat(|s| (s.builder.attacks, s.attacks)), (2, 0));
    assert!(!builder::due(&b));
    assert!(builder::next_visit(&b) > b.now());
}

#[test]
fn off_means_off() {
    let w = World::new();
    assert!(!builder::due(&bot_on(w.clone(), &[])));
    let b = start(&w, "off", &[]);
    builder::run(&b, None).ok().unwrap();
    // nothing was collected or upgraded: the Build menu was never opened
    w.with(|s| assert!(!s.done.iter().filter_map(|d| tapped(d)).any(|p| near(p, (1495, 800), 12))));
}

#[test]
fn without_a_boat_the_next_try_is_much_later() {
    let w = World::new();
    w.with(|s| s.boat = false);
    let b = start(&w, "young", &[]);
    assert_eq!(builder::run(&b, None).ok(), Some(Visit::Skipped));
    w.with(|s| s.now += 3700.0);
    assert!(builder::due(&b));
    assert_eq!(builder::run(&b, None).ok(), Some(Visit::Skipped));
    w.with(|s| s.now += 5.0 * 3600.0);
    assert!(!builder::due(&b));
    w.with(|s| s.now += 3700.0);
    assert!(builder::due(&b));
}

#[test]
fn a_refused_card_goes_somewhere_else() {
    let w = World::new();
    w.with(|s| s.stubborn = true);
    let b = start(&w, "stubborn", &[("BB_ATTACKS_PER_VISIT", json!(1))]);
    assert_eq!(builder::run(&b, None).ok(), Some(Visit::Played));
    w.with(|s| assert!(!s.waiting && s.dropped_at.iter().any(|p| p.0 > 1000)));
}

#[test]
fn quick_surrender() {
    let w = World::new();
    let b = start(&w, "quick", &[("BB_ATTACKS_PER_VISIT", json!(1)), ("BB_QUICK_SURRENDER", json!(true))]);
    let t = b.now();
    assert_eq!(builder::run(&b, None).ok(), Some(Visit::Played));
    w.with(|s| assert!(s.surrendered && s.dropped_at.len() == 1));
    assert!(b.now() - t < 60.0);
}

#[test]
fn a_frozen_game_is_noticed() {
    let w = World::new();
    w.with(|s| s.frozen = true);
    let b = start(&w, "frozen", &[]);
    // the search does not see a countdown either, so this one is lost before or in the battle
    assert!(matches!(builder::run(&b, None), Err(Halt::Lost(_))));
}

#[test]
fn only_the_builder_base_stays_there() {
    let w = World::new();
    let b = start(&w, "only", &[("BB_ONLY", json!(true))]);
    builder::run_only(&b).ok().unwrap();
    w.with(|s| assert_eq!((s.at, s.battles), (At::Base, 2)));
    assert_eq!(b.stat(|s| s.attacks), 2, "these battles count for the end conditions");
    builder::go_home(&b).ok().unwrap();
    w.with(|s| assert_eq!(s.at, At::Home));
}

#[test]
fn taking_turns_ends_by_time() {
    let w = World::new();
    let b = start(&w, "turns", &[("BB_ROTATE", json!(true)), ("BB_HOME_MINUTES", json!(10)), ("BB_VISIT_MINUTES", json!(5))]);
    let mut r = Rotation::new(&b).unwrap();
    assert!(!r.home_due(&b));
    w.with(|s| s.now += 601.0);
    assert!(r.home_due(&b));
    r.not_counted(60.0);
    assert!(!r.home_due(&b));
    let f = b.grab().ok().unwrap();
    assert!(!r.home_full(&b, &f), "no bar is full on this screen");
    assert!(!r.builder_full(&b, &f), "no amounts were typed in");
    let t = b.now();
    assert_eq!(builder::run(&b, Some(&mut r)).ok(), Some(Visit::Played));
    assert!(b.now() - t > 300.0 && w.with(|s| s.battles) >= 2);
    r.leave_when(|_| true);
    let before = w.with(|s| s.battles);
    builder::run(&b, Some(&mut r)).ok().unwrap();
    w.with(|s| assert_eq!((s.battles, s.at), (before, At::Home)));
    // each of these leaves no home village to return to, or switches it off
    for (key, on) in [("BB_ROTATE", false), ("BB_ATTACKS_ENABLED", false), ("BB_ONLY", true), ("DONATE_ONLY", true)] {
        let b = start(&w, "turns", &[("BB_ROTATE", json!(true)), (key, json!(on))]);
        assert!(!rotation::enabled(&b.cfg()), "{key}");
    }
}

#[test]
fn the_bar_of_a_battle() {
    let mut s = plain([40, 40, 40]);
    block(&mut s, (254, 735, 354, 835), BLUE);
    let bar = Bar::read(&core3::Frame::new(s));
    assert_eq!((bar.waiting(), bar.deployed()), (vec![CARD], vec![]));
    // a hurt troop: its ribbon is red and short, the rest is dark green when its ability is ready and grey when not
    let hurt = |rest: [u8; 3]| {
        let mut s = plain([40, 40, 40]);
        block(&mut s, (254, 755, 354, 778), rest);
        block(&mut s, (254, 755, 274, 778), [40, 80, 200]);
        Bar::read(&core3::Frame::new(s)).deployed()
    };
    assert_eq!((hurt([16, 56, 41]), hurt([46, 46, 46])), (vec![CARD], vec![]));
}

#[test]
fn free_boost_only_when_it_says_so() {
    use village::reading::Line;
    let l = |text: &str, conf: f32, at: Pt| Line { text: text.into(), conf, area: (at.0 - 40, at.1 - 10, at.0 + 40, at.1 + 10) };
    let tower = || l("Clock Tower (Level 8)", 90.0, (800, 120));
    assert_eq!(builder::free_boost(&[tower(), l("Free Boost", 90.0, (900, 250))]), Some((900, 790)));
    assert_eq!(builder::free_boost(&[tower(), l("Boost", 90.0, (900, 250))]), None);
    assert_eq!(builder::free_boost(&[tower(), l("Free Boost 10", 90.0, (900, 250))]), None);
    assert_eq!(builder::free_boost(&[l("Free Boost", 90.0, (900, 250))]), None, "another building");
    assert_eq!(builder::free_boost(&[tower(), l("Free Boost", 50.0, (900, 250))]), None);
}

#[test]
fn times_of_the_builders() {
    assert_eq!(timers::parse_time("3d21h"), Some(3 * 86400 + 21 * 3600));
    assert_eq!(timers::parse_time("40m0s"), Some(2400));
    assert_eq!(timers::parse_time("5d"), Some(5 * 86400));
    for wrong in ["", "3d", "3d2", "0d4h", "3d5m", "25h", "03h", "3?h", "h", "1d2h3m"] {
        assert_eq!(timers::parse_time(wrong).is_some(), wrong == "3d", "{wrong}");
    }
    let w = World::new();
    let b = start(&w, "times", &[]);
    assert!(!timers::due(&b, true), "nobody asks for them");
    timers::want(&b);
    assert!(timers::due(&b, false));
    let t = timers::Times { account: "Base".into(), updated_at: 1000.0, free: Some(1), items: vec![("Cannon".into(), None), ("Mortar".into(), Some(8200.0)), ("X-Bow".into(), Some(900.0))] };
    let text = timers::text(&t, 1000.0);
    assert!(text.starts_with("Builders of Base, read just now\nFree then: 1\n- X-Bow: finished\n- Mortar: 2h 0m left (about "), "{text}");
    assert!(text.ends_with("- Cannon: time not read"));
}
