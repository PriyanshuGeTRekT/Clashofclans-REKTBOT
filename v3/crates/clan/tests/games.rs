//! Clan Games in a made-up game: a village, the Events window, the page of challenges with its panels.
use clan::games::{self, ArmyState, OnlyGate};
use core3::testing::*;
use core3::{Bot, Gate, Img, Pt};
use imgproc::{resize, scale, Interp};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const BLUE: [u8; 3] = [200, 141, 82];
const TEAL: [u8; 3] = [130, 110, 20];
const GREY: [u8; 3] = [120, 120, 120];
const YELLOW: [u8; 3] = [59, 196, 230];
const RED: [u8; 3] = [40, 40, 230];
const TILE_X: [i32; 4] = [603, 796, 989, 1183];
const START: Pt = (1000, 610);
const TRASH: Pt = (1225, 610);
const OKAY: Pt = (974, 579);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Home,
    Events,
    Page,
    Panel(usize),
    Question,
}

#[derive(Clone)]
struct Game {
    place: Place,
    /// (Builder Base, picture, points) of each tile; the first one is where a running challenge shows
    tiles: Vec<(bool, &'static str, &'static str)>,
    running: Option<&'static str>,
    failed: bool,
    cooldown: bool,
    /// Clan Games are in the Events window
    open: bool,
    /// the running tile can't be told by its colour
    pale: bool,
    score: &'static str,
    started: Vec<&'static str>,
    trashed: usize,
}

impl Default for Game {
    fn default() -> Game {
        Game { place: Place::Home, tiles: vec![], running: None, failed: false, cooldown: false, open: true, pale: false, score: "",
            started: vec![], trashed: 0 }
    }
}

fn fill(s: &mut Img, a: core3::Area, colour: [u8; 3]) {
    paint(s, &Img { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, c: 3, d: colour.repeat(((a.2 - a.0) * (a.3 - a.1)) as usize) }, (a.0, a.1));
}

fn number(s: &mut Img, text: &str, at: Pt, high: usize) {
    let mut x = at.0;
    for c in text.chars() {
        // the slash looks like a 7 to the reader
        let digit = if c == '/' { '7' } else { c };
        let d = Img::load(&core3::paths::app(&format!("templates/digits/ui/{digit}.png"))).unwrap();
        let d = resize(&d, d.w * high / d.h, high, Interp::Area).map(|v| if v > 150 { 255 } else { 0 });
        paint(s, &d, (x, at.1));
        x += d.w as i32 + 3;
    }
}

fn tile_at(i: usize) -> Pt {
    (TILE_X[i % 4], if i < 4 { 160 } else { 400 })
}

impl Game {
    fn paint(&self) -> Img {
        let mut s = home();
        put(&mut s, "ui_events_button", (395, 834));
        if self.place == Place::Home {
            return s;
        }
        let mut s = s.map(|v| v / 3);
        if self.place == Place::Events {
            put(&mut s, "events_title", (800, 67));
            if self.open {
                put(&mut s, "cg_event_title", (500, 300));
                put(&mut s, "cg_event_open", (1200, 400));
            }
            return s;
        }
        for (i, (builder, picture, points)) in self.tiles.iter().enumerate() {
            let (x, y) = tile_at(i);
            let busy = self.running.is_some();
            let (picture, colour) = match (i, self.running) {
                (0, Some(name)) => (name, if self.pale { GREY } else { YELLOW }),
                (0, None) if self.failed => ("", RED),
                _ => (*picture, if busy && !self.pale { GREY } else if *builder { TEAL } else { BLUE }),
            };
            fill(&mut s, (x, y, x + 165, y + 200), colour);
            if let Some(t) = vision().group("clangames").get(picture).filter(|_| !busy || self.pale || i == 0) {
                paint(&mut s, &t.img, (x, y));
            }
            fill(&mut s, (x, y, x + 12, y + 200), colour);
            if !busy && !points.is_empty() {
                fill(&mut s, (x + 8, y + 150, x + 130, y + 190), [40, 160, 60]);
                number(&mut s, points, (x + 30, y + 158), 24);
            }
        }
        number(&mut s, self.score, (230, 800), 24);
        if self.cooldown {
            put(&mut s, "ui_cooldown", (977, 350));
        }
        match self.place {
            Place::Panel(i) => {
                fill(&mut s, (860, 520, 1430, 683), [30, 30, 30]);
                if i == 0 && (self.running.is_some() || self.failed) {
                    put(&mut s, "ui_trash", TRASH);
                } else if self.running.is_none() {
                    put(&mut s, "ui_start", START);
                }
            }
            Place::Question => {
                fill(&mut s, (500, 200, 1200, 683), [30, 30, 30]);
                put(&mut s, "ui_okay", OKAY);
            }
            _ => {}
        }
        s
    }

    fn tap(&mut self, at: Pt) {
        let hit = |p: Pt, by| near(at, p, by);
        let tile = (0..self.tiles.len()).find(|i| {
            let t = tile_at(*i);
            (t.0..t.0 + 165).contains(&at.0) && (t.1..t.1 + 200).contains(&at.1)
        });
        self.place = match self.place {
            Place::Home if hit((395, 834), 20) => Place::Events,
            Place::Events if self.open && hit((1200, 400), 40) => Place::Page,
            Place::Events if hit((1320, 66), 20) => Place::Home,
            Place::Page if hit((1421, 59), 20) => Place::Home,
            Place::Page => tile.map_or(Place::Page, Place::Panel),
            Place::Panel(_) if hit((1421, 59), 20) => Place::Page,
            Place::Panel(i) if self.running.is_none() && !self.failed && hit(START, 50) => {
                self.running = Some(self.tiles[i].1);
                self.started.push(self.tiles[i].1);
                Place::Panel(0)
            }
            Place::Panel(0) if hit(TRASH, 40) => {
                if self.failed {
                    self.failed = false;
                    Place::Page
                } else {
                    Place::Question
                }
            }
            // another challenge opens its own panel
            Place::Panel(i) => Place::Panel(tile.unwrap_or(i)),
            Place::Question if hit(OKAY, 60) => {
                (self.running, self.cooldown) = (None, true);
                self.trashed += 1;
                Place::Page
            }
            p => p,
        };
    }
}

type Shared = Arc<Mutex<Game>>;

fn play(game: Game, settings: &[(&str, Value)]) -> (Bot, Arc<Fake>, Shared) {
    let first = game.paint();
    let g = Arc::new(Mutex::new(game));
    let inner = g.clone();
    let fake = Fake::new(first, move |s, what| {
        if let Some(at) = tapped(what) {
            let mut g = inner.lock().unwrap();
            g.tap(at);
            s.screen = g.paint();
        }
    });
    let mut all: Vec<(&str, Value)> = vec![("CLAN_GAMES", json!(true)), ("SELECTED_ARMY_SLOT", json!(8)), ("SELECTED_ATTACK_STRATEGY", json!("edragon"))];
    all.extend(settings.iter().cloned());
    (bot(fake.clone(), &all), fake, g)
}

fn change(fake: &Fake, g: &Shared, f: impl FnOnce(&mut Game)) {
    let mut g = g.lock().unwrap();
    f(&mut g);
    fake.scene.lock().unwrap().screen = g.paint();
}

fn three() -> Vec<(bool, &'static str, &'static str)> {
    vec![(true, "", ""), (false, "cg_goldgrab", "200"), (false, "cgarmy_dragon", "400"), (false, "cg_destroyxbow", "100")]
}

#[test]
fn the_challenge_with_the_most_points_is_started() {
    let (b, _, g) = play(Game { tiles: three(), score: "1648/10000", ..Default::default() }, &[]);
    games::run(&b).unwrap();
    let seen = g.lock().unwrap().clone();
    assert_eq!(seen.started, ["cgarmy_dragon"]);
    assert_eq!((seen.trashed, seen.place), (0, Place::Home), "the window is closed again");
    assert!(games::pending_edit(&b), "the army needs a Dragon");
    let s = games::status(&b).unwrap();
    assert_eq!((s.state, s.challenge.as_deref(), s.points), ("Playing a challenge", Some("dragon"), Some(1648)));
}

#[test]
fn off_means_off() {
    for off in [("CLAN_GAMES", json!(false)), ("HOME_ATTACK_ONLY", json!(true))] {
        let (b, fake, _) = play(Game { tiles: three(), ..Default::default() }, &[off]);
        games::run(&b).unwrap();
        assert_eq!(games::before_attack(&b).unwrap(), ArmyState::Ready);
        assert_eq!(games::only_gate(&b).unwrap(), OnlyGate::Attack);
        assert!(fake.done().is_empty() && games::status(&b).is_none() && !games::active(&b));
    }
}

#[test]
fn the_players_wishes_count() {
    let started = |settings: &[(&str, Value)]| {
        let (b, _, g) = play(Game { tiles: three(), ..Default::default() }, settings);
        games::run(&b).unwrap();
        let g = g.lock().unwrap();
        (g.started.clone(), g.trashed)
    };
    assert_eq!(started(&[("CG_FIRST", json!("easy"))]).0, ["cg_goldgrab"]);
    assert_eq!(started(&[("CG_PICK", json!("x bows, Miner"))]).0, ["cg_destroyxbow"]);
    assert_eq!(started(&[("CG_DISABLED_CHALLENGES", json!(["cgarmy_dragon"]))]).0, ["cg_goldgrab"]);
    let few = ("CG_MIN_POINTS", json!(500));
    assert_eq!(started(&[few.clone(), ("CG_NOTHING", json!("wait"))]), (vec![], 0));
    assert_eq!(started(&[few.clone(), ("CG_NOTHING", json!("best"))]).0, ["cgarmy_dragon"]);
    // thrown away: the Builder Base one, it is no loss
    assert_eq!(started(&[few, ("CG_NOTHING", json!("swap"))]), (vec![""], 1));
}

#[test]
fn a_hero_challenge_is_played_only_when_ticked() {
    let tiles = vec![(false, "cghero_king", "300"), (false, "cg_goldgrab", "200")];
    let (b, _, g) = play(Game { tiles: tiles.clone(), ..Default::default() }, &[]);
    games::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().started, ["cg_goldgrab"]);
    let (b, _, g) = play(Game { tiles, ..Default::default() }, &[("CG_PICK", json!("Barbarian King"))]);
    games::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().started, ["cghero_king"]);
}

#[test]
fn waiting_sets_the_time_of_the_next_look() {
    let (b, fake, _) = play(Game { tiles: three(), ..Default::default() },
        &[("CG_MIN_POINTS", json!(500)), ("CG_NOTHING", json!("wait")), ("CG_LOOK_MINUTES", json!(20))]);
    games::run(&b).unwrap();
    let taps = fake.taps().len();
    games::run(&b).unwrap();
    assert_eq!(fake.taps().len(), taps, "not due yet");
    b.wait(1201.0).unwrap();
    games::run(&b).unwrap();
    assert!(fake.taps().len() > taps);
}

#[test]
fn a_running_challenge_is_left_alone() {
    let (b, fake, g) = play(Game { tiles: three(), running: Some("cgarmy_miner"), ..Default::default() }, &[("CG_MIN_POINTS", json!(500))]);
    for pale in [false, true] {
        change(&fake, &g, |g| g.pale = pale);
        games::run(&b).unwrap();
        let g = g.lock().unwrap();
        assert!(g.started.is_empty() && g.trashed == 0 && g.running.is_some());
        assert_eq!(games::status(&b).unwrap().state, "Playing a challenge", "pale {pale}: its Trash button tells");
        assert_eq!(g.place, Place::Home);
    }
}

#[test]
fn a_failed_challenge_is_removed_and_the_next_one_started() {
    let (b, _, g) = play(Game { tiles: three(), failed: true, ..Default::default() }, &[]);
    games::run(&b).unwrap();
    let g = g.lock().unwrap();
    assert!(!g.failed);
    assert_eq!(g.started, ["cgarmy_dragon"]);
}

#[test]
fn enough_points_end_it() {
    let (b, fake, g) = play(Game { tiles: three(), score: "4100/10000", ..Default::default() }, &[("CG_STOP_AT", json!(4000)), ("CG_ONLY", json!(true))]);
    games::run(&b).unwrap();
    assert!(g.lock().unwrap().started.is_empty());
    let n = fake.taps().len();
    games::run(&b).unwrap();
    assert_eq!(fake.taps().len(), n);
    assert!(matches!(games::only_gate(&b).unwrap(), OnlyGate::Leave(Gate::End(_))));
    // the player wants more after all
    let mut c = (*b.cfg()).clone();
    c.set("CG_STOP_AT", 5000);
    b.set_cfg(c);
    games::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().started, ["cgarmy_dragon"]);
}

#[test]
fn not_open_is_believed_only_after_some_minutes() {
    let (b, fake, _) = play(Game { open: false, ..Default::default() }, &[("CG_ONLY", json!(true))]);
    for _ in 0..2 {
        games::run(&b).unwrap();
        assert!(!matches!(games::only_gate(&b).unwrap(), OnlyGate::Leave(Gate::End(_))));
    }
    assert!(fake.done().iter().any(|d| d.contains("force-stop")), "it rests with the game closed");
    b.wait(601.0).unwrap();
    games::run(&b).unwrap();
    assert!(matches!(games::only_gate(&b).unwrap(), OnlyGate::Leave(Gate::End(_))));
}

#[test]
fn only_clan_games_rests_or_attacks_on() {
    let cool = || Game { tiles: three(), cooldown: true, ..Default::default() };
    let (b, fake, _) = play(cool(), &[("CG_ONLY", json!(true))]);
    games::run(&b).unwrap();
    let start = b.now();
    assert_eq!(games::only_gate(&b).unwrap(), OnlyGate::Leave(Gate::Relaunch));
    assert!(b.now() - start >= 600.0 && fake.done().iter().any(|d| d.contains("force-stop")));

    let (b, fake, _) = play(cool(), &[("CG_ONLY", json!(true)), ("CG_WAITING", json!("attack"))]);
    games::run(&b).unwrap();
    assert_eq!(games::only_gate(&b).unwrap(), OnlyGate::Attack);
    let n = fake.taps().len();
    games::run(&b).unwrap();
    assert_eq!((games::only_gate(&b).unwrap(), fake.taps().len()), (OnlyGate::Attack, n), "no look before the time is up");
}

#[test]
fn an_unreadable_window_does_not_stop_the_attacks_for_a_running_challenge() {
    let (b, fake, g) = play(Game { tiles: three(), running: Some("cg_goldgrab"), ..Default::default() }, &[("CG_ONLY", json!(true))]);
    games::run(&b).unwrap();
    change(&fake, &g, |g| {
        g.tiles.clear();
        g.running = None;
    });
    for _ in 0..3 {
        games::run(&b).unwrap();
        assert_eq!(games::only_gate(&b).unwrap(), OnlyGate::Attack);
    }
    games::run(&b).unwrap();
    assert_eq!(games::only_gate(&b).unwrap(), OnlyGate::Again, "only a few times");
}

#[test]
fn a_super_troop_challenge_that_never_ends_is_thrown_away() {
    let (b, _, g) = play(Game { tiles: three(), running: Some("cgsuper_yeti"), ..Default::default() }, &[]);
    for _ in 0..6 {
        games::run(&b).unwrap();
        assert!(games::uses_request(&b));
    }
    assert_eq!(g.lock().unwrap().trashed, 0);
    games::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().trashed, 1);
    assert!(!games::uses_request(&b));
}

#[test]
fn every_account_has_its_own_challenge() {
    let (b, fake, _) = play(Game { tiles: three(), ..Default::default() }, &[]);
    let settings = (*b.cfg()).clone();
    let switch = |name: &str| {
        b.set_account(Some(name));
        b.set_cfg(settings.clone());
    };
    switch("one");
    games::run(&b).unwrap();
    assert!(games::pending_edit(&b));
    switch("two");
    let n = fake.taps().len();
    assert!(!games::pending_edit(&b) && !games::at_home(&b).unwrap());
    assert_eq!(games::before_attack(&b).unwrap(), ArmyState::Ready);
    assert_eq!(fake.taps().len(), n, "the army of the other account stays as it is");
    switch("one");
    assert!(games::pending_edit(&b));
}

// ---- the army ----

/// The army screen with the troop picker: cards in the row (a place per kind), two pages of the picker.
struct Army {
    row: Vec<(&'static str, usize)>,
    room: usize,
    size: usize,
    unlocked: bool,
    page: usize,
    open: bool,
}

const PICKER: [&[&str]; 2] = [&["edit_army_edragon", "edit_army_balloon"], &["edit_army_dragon"]];

impl Army {
    fn paint(&self) -> Img {
        if !self.open {
            return home();
        }
        let mut s = plain([90, 60, 50]);
        for (i, (unit, _)) in self.row.iter().filter(|r| r.1 > 0).enumerate() {
            let x = 760 + 128 * i as i32;
            let t = vision().group("army_edit")[*unit].img.clone();
            paint(&mut s, &scale(&t, 0.8, 0.8, Interp::Area), (x - 30, 301 - 30));
            fill(&mut s, (x + 25, 253, x + 49, 277), [230, 230, 230]);
        }
        // a picker that looks the same after a swipe is at its end
        fill(&mut s, (0, 800, 1600, 880), [[20, 20, 20], [140, 120, 90]][self.page]);
        for (i, unit) in PICKER[self.page].iter().enumerate() {
            let x = 200 + 300 * i as i32 + 60 * self.page as i32;
            let mut t = vision().group("army_edit")[*unit].img.clone();
            if *unit == "edit_army_dragon" && (self.room < self.size || !self.unlocked) {
                t = imgproc::gray_to_bgr(&imgproc::gray(&t));
            }
            paint(&mut s, &t, (x - 37, 700 - 37));
            if self.unlocked {
                fill(&mut s, (x - 10, 742, x + 10, 760), [255, 255, 255]);
            }
        }
        s
    }

    fn act(&mut self, what: &str) {
        if what.starts_with("swipe 1100") {
            self.page = 1;
        } else if what.starts_with("swipe 528") {
            self.page = 0;
        }
        let Some(at) = tapped(what) else { return };
        if near(at, (1547, 81), 10) {
            self.open = false;
        }
        if (245..285).contains(&at.1) && at.0 > 780 {
            let i = ((at.0 - 760) / 128) as usize;
            if let Some(r) = self.row.iter_mut().filter(|r| r.1 > 0).nth(i) {
                r.1 -= 1;
                self.room += if r.0 == "edit_army_dragon" { self.size } else { 1 };
            }
        }
        for (i, unit) in PICKER[self.page].iter().enumerate() {
            let x = 200 + 300 * i as i32 + 60 * self.page as i32;
            let size = if *unit == "edit_army_dragon" { self.size } else { 1 };
            if near(at, (x, 700), 20) && self.room >= size && self.unlocked {
                self.room -= size;
                match self.row.iter_mut().find(|r| r.0 == *unit) {
                    Some(r) => r.1 += 1,
                    None => self.row.push((unit, 1)),
                }
            }
        }
    }
}

/// The bot with a running Dragon challenge, then the army screen.
fn dragon(settings: &[(&str, Value)], size: usize, unlocked: bool) -> (Bot, Arc<Fake>, Arc<Mutex<Army>>) {
    let game = Arc::new(Mutex::new(Game { tiles: three(), running: Some("cgarmy_dragon"), ..Default::default() }));
    let army = Arc::new(Mutex::new(Army { row: vec![("edit_army_edragon", 8), ("edit_army_balloon", 5)], room: 0, size, unlocked, page: 0, open: true }));
    let (g, a) = (game.clone(), army.clone());
    let start = game.lock().unwrap().paint();
    let fake = Fake::new(start, move |s, what| {
        if s.step == 0 {
            let mut g = g.lock().unwrap();
            if let Some(at) = tapped(what) {
                g.tap(at);
                s.screen = g.paint();
            }
        } else {
            let mut a = a.lock().unwrap();
            a.act(what);
            s.screen = a.paint();
        }
    });
    let mut all = vec![("CLAN_GAMES", json!(true)), ("SELECTED_ARMY_SLOT", json!(8)), ("SELECTED_ATTACK_STRATEGY", json!("barch"))];
    all.extend(settings.iter().cloned());
    let b = bot(fake.clone(), &all);
    games::run(&b).unwrap();
    assert!(games::pending_edit(&b));
    show_army(&fake, &army);
    (b, fake, army)
}

fn show_army(fake: &Fake, army: &Mutex<Army>) {
    let mut a = army.lock().unwrap();
    (a.open, a.page) = (true, 0);
    let mut s = fake.scene.lock().unwrap();
    s.step = 1;
    s.screen = a.paint();
}

#[test]
fn the_current_army_is_changed_and_put_back() {
    let (b, fake, army) = dragon(&[], 3, true);
    assert_eq!(games::before_attack(&b).unwrap(), ArmyState::Ready);
    assert_eq!(army.lock().unwrap().row, [("edit_army_edragon", 5), ("edit_army_balloon", 5), ("edit_army_dragon", 1)], "as few out as needed");
    games::battle_done(&b, 2);
    assert!(games::at_home(&b).unwrap() && !games::at_home(&b).unwrap());
    assert!(!games::pending_edit(&b));
    show_army(&fake, &army);
    assert_eq!(games::before_attack(&b).unwrap(), ArmyState::Ready);
    assert_eq!(army.lock().unwrap().row, [("edit_army_edragon", 8), ("edit_army_balloon", 5), ("edit_army_dragon", 0)]);
    let n = fake.taps().len();
    show_army(&fake, &army);
    games::before_attack(&b).unwrap();
    assert_eq!(fake.taps().len(), n, "put back once");
}

#[test]
fn an_attack_without_a_star_starts_again_from_the_base_army() {
    let (b, _, _) = dragon(&[], 1, true);
    games::before_attack(&b).unwrap();
    games::battle_done(&b, 0);
    assert!(games::at_home(&b).unwrap(), "the base army is selected first");
    assert!(games::pending_edit(&b), "the challenge still waits for its attack");
}

#[test]
fn a_troop_that_is_not_unlocked_is_never_tried_again() {
    let (b, fake, army) = dragon(&[], 1, false);
    assert_eq!(games::before_attack(&b).unwrap(), ArmyState::SelectArmyAgain);
    assert!(!army.lock().unwrap().open, "the windows are closed by their X");
    assert_eq!(b.cfg().names("CG_DISABLED_CHALLENGES"), ["cgarmy_dragon"]);
    // the next look throws the challenge away
    fake.scene.lock().unwrap().step = 0;
    let game = Game { tiles: three(), running: Some("cgarmy_dragon"), ..Default::default() };
    fake.scene.lock().unwrap().screen = game.paint();
    games::run(&b).unwrap();
    assert!(fake.taps().iter().any(|t| near(*t, TRASH, 8)) && fake.taps().iter().any(|t| near(*t, OKAY, 8)));
    assert!(!games::pending_edit(&b));
}

#[test]
fn a_troop_in_the_army_changes_nothing() {
    let (b, fake, army) = dragon(&[], 1, true);
    army.lock().unwrap().row.push(("edit_army_dragon", 1));
    let before = army.lock().unwrap().row.clone();
    show_army(&fake, &army);
    assert_eq!(games::before_attack(&b).unwrap(), ArmyState::Ready);
    assert_eq!(army.lock().unwrap().row, before);
    assert!(!games::pending_edit(&b));
}
