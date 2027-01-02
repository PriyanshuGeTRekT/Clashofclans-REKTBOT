//! Raid weekends and the Capital Treasury in a made-up game.
use clan::capital;
use core3::testing::*;
use core3::{Area, Bot, Halt, Img, Pt};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const AIRSHIP: Pt = (600, 400);
const HOME: Pt = (105, 800);
const DISTRICT: Pt = (905, 840);
const ATTACK: Pt = (900, 760);
const YES: Pt = (1240, 500);
const END: Pt = (800, 650);
const NEXT: Pt = (800, 805);
const LINE: Pt = (800, 500);
const TREASURY: Pt = (900, 780);
const GIVE: Pt = (1190, 790);
const BUILDINGS: [Pt; 3] = [(430, 230), (830, 240), (1130, 330)];
/// Troops land only here.
const STRIP: Area = (380, 500, 1300, 640);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Home,
    Capital,
    /// the clan finished a raid: a window covers the Capital, its title too
    Finished,
    Upgrades,
    Peak,
    Treasury,
    Raid,
    District,
    Question,
    Battle,
    End,
}

#[derive(Clone)]
struct Game {
    place: Place,
    raid: bool,
    attacks: usize,
    made: usize,
    /// the district's Attack button can be pressed
    red: bool,
    /// the green button is on the question
    yes: bool,
    /// (is a spell, how many are left)
    cards: Vec<(bool, usize)>,
    /// the army of every attack
    army: Vec<(bool, usize)>,
    chosen: Option<usize>,
    bare: bool,
    spells: Vec<Pt>,
    wasted: usize,
    line: bool,
    gold: usize,
    /// the airship brings nobody anywhere
    broken: bool,
    /// that window waits behind the flight
    finished: bool,
    /// so many taps on the map until the zero shows
    late: usize,
}

impl Default for Game {
    fn default() -> Game {
        Game { place: Place::Home, raid: true, attacks: 2, made: 0, red: true, yes: true, cards: vec![], army: army(), chosen: None, bare: false,
            spells: vec![], wasted: 0, line: true, gold: 900, broken: false, finished: false, late: 0 }
    }
}

fn army() -> Vec<(bool, usize)> {
    vec![(false, 5), (true, 3), (false, 2)]
}

fn fill(s: &mut Img, a: Area, colour: [u8; 3]) {
    paint(s, &Img { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, c: 3, d: colour.repeat(((a.2 - a.0) * (a.3 - a.1)) as usize) }, (a.0, a.1));
}

/// A grey picture in the colour of a button.
fn tinted(s: &mut Img, key: &str, at: Pt, colour: [f32; 3]) {
    let t = &vision().get(key).unwrap().img;
    let d = t.d.iter().flat_map(|v| colour.map(|c| (*v as f32 * c) as u8)).collect();
    paint(s, &Img { w: t.w, h: t.h, c: 3, d }, (at.0 - t.w as i32 / 2, at.1 - t.h as i32 / 2));
}

fn card(i: usize) -> i32 {
    178 + (126.4 * i as f64).round() as i32
}

impl Game {
    fn paint(&self) -> Img {
        let mut s = plain([70, 150, 90]);
        match self.place {
            Place::Home => {
                s = home();
                put(&mut s, "capital_airship", AIRSHIP);
                if self.attacks > 0 {
                    // the red sign with the number of attacks
                    fill(&mut s, (AIRSHIP.0 - 20, AIRSHIP.1 - 48, AIRSHIP.0 + 20, AIRSHIP.1 - 14), [40, 40, 230]);
                }
            }
            Place::Finished => put(&mut s, "capital_next_raid", NEXT),
            Place::Capital => put(&mut s, "capital_title", (800, 62)),
            Place::Upgrades => {
                put(&mut s, "capital_title", (800, 62));
                if self.line {
                    put(&mut s, "capital_treasury_line", LINE);
                }
            }
            Place::Peak => put(&mut s, "capital_treasury_button", TREASURY),
            Place::Treasury => {
                put(&mut s, "capital_treasury_title", (800, 55));
                fill(&mut s, (1105, 774, 1275, 845), if self.gold > 0 { [40, 190, 90] } else { [120, 120, 120] });
                put(&mut s, "capital_contribute", GIVE);
                fill(&mut s, (1395, 35, 1500, 68), if self.gold > 0 { [240, 240, 240] } else { [60, 60, 60] });
            }
            Place::Raid | Place::District | Place::Question => {
                put(&mut s, "capital_attacking_raid", (800, 62));
                if self.attacks == 0 && self.late == 0 {
                    put(&mut s, "capital_attacks_zero", (1477, 693));
                }
                if self.place == Place::District {
                    tinted(&mut s, "capital_attack_grey", ATTACK, if self.red { [0.2, 0.35, 1.0] } else { [0.9; 3] });
                }
                if self.place == Place::Question {
                    put(&mut s, "capital_attack_now", (800, 130));
                    if self.yes {
                        tinted(&mut s, "capital_attack_confirm", YES, [0.2, 1.0, 0.35]);
                    }
                }
            }
            Place::Battle => {
                fill(&mut s, (30, 640, 200, 700), [40, 40, 230]);
                fill(&mut s, (0, 735, 1600, 900), [40, 40, 40]);
                for at in BUILDINGS.iter().filter(|_| !self.bare) {
                    for (i, j) in (0..16).flat_map(|i| (0..12).map(move |j| (i, j))) {
                        let (x, y) = (at.0 - 64 + i * 8, at.1 - 48 + j * 8);
                        fill(&mut s, (x, y, x + 8, y + 8), if (i + j) % 2 == 0 { [60; 3] } else { [230; 3] });
                    }
                }
                for (i, (_, left)) in self.cards.iter().enumerate() {
                    let x = card(i);
                    fill(&mut s, (x - 58, 735, x + 58, 895), if *left > 0 { [150; 3] } else { [70; 3] });
                    fill(&mut s, (x - 50, 740, x - 50 + 10 * *left as i32, 760), [255; 3]);
                }
            }
            Place::End => put(&mut s, "capital_end_map", END),
        }
        s
    }

    fn tap(&mut self, at: Pt) {
        let hit = |p: Pt, by| near(at, p, by);
        self.late -= (self.place == Place::Raid && self.late > 0) as usize;
        self.place = match self.place {
            Place::Home if hit(AIRSHIP, 40) && !self.broken => if self.finished { Place::Finished } else { Place::Capital },
            Place::Finished if hit(NEXT, 60) => {
                self.finished = false;
                Place::Raid
            }
            Place::Finished if hit((1354, 102), 20) => {
                self.finished = false;
                Place::Capital
            }
            Place::Capital if hit(HOME, 20) => Place::Home,
            Place::Capital if hit((1495, 815), 20) && self.raid => Place::Raid,
            Place::Capital if hit((680, 33), 10) => Place::Upgrades,
            Place::Upgrades if hit((680, 33), 10) => Place::Capital,
            Place::Upgrades if self.line && hit(LINE, 30) => Place::Peak,
            Place::Peak if hit(TREASURY, 30) => Place::Treasury,
            Place::Peak if hit(HOME, 20) => Place::Capital,
            Place::Treasury if hit((1313, 50), 15) => Place::Peak,
            Place::Treasury if hit((GIVE.0, GIVE.1 + 15), 15) => {
                self.gold = 0;
                Place::Treasury
            }
            Place::Raid if hit(HOME, 20) => Place::Capital,
            Place::Raid if hit(DISTRICT, 20) => Place::District,
            Place::District if hit(ATTACK, 60) && self.red => Place::Question,
            Place::District if hit((1590, 400), 8) => Place::Raid,
            Place::Question if hit(YES, 60) && self.yes => {
                (self.cards, self.attacks, self.chosen) = (self.army.clone(), self.attacks - 1, None);
                Place::Battle
            }
            Place::Battle => self.fight(at),
            Place::End if hit(END, 30) => {
                self.made += 1;
                Place::Raid
            }
            p => p,
        };
    }

    fn fight(&mut self, at: Pt) -> Place {
        if at.1 > 735 {
            self.chosen = (0..self.cards.len()).find(|i| (card(*i) - at.0).abs() < 50);
        } else if let Some(i) = self.chosen {
            let (spell, left) = &mut self.cards[i];
            if *left > 0 {
                if *spell {
                    *left -= 1;
                    self.spells.push(at);
                } else if (STRIP.0..STRIP.2).contains(&at.0) && (STRIP.1..STRIP.3).contains(&at.1) {
                    *left -= 1;
                } else {
                    self.wasted += 1;
                }
            }
        }
        // over when the troops are gone, spells may be left
        if self.cards.iter().all(|c| c.0 || c.1 == 0) { Place::End } else { Place::Battle }
    }
}

fn play(game: Game, settings: &[(&str, Value)]) -> (Bot, Arc<Fake>, Arc<Mutex<Game>>) {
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
    (bot(fake.clone(), settings), fake, g)
}

fn raids() -> (&'static str, Value) {
    ("CAPITAL_RAIDS_ENABLED", json!(true))
}

fn give() -> (&'static str, Value) {
    ("CAPITAL_CONTRIBUTE", json!(true))
}

fn on_building(at: Pt) -> bool {
    BUILDINGS.iter().any(|b| near(at, *b, 70))
}

#[test]
fn nothing_happens_without_its_setting() {
    for settings in [vec![], vec![raids(), give(), ("HOME_ATTACK_ONLY", json!(true))]] {
        let (b, fake, _) = play(Game::default(), &settings);
        assert!(!capital::due(&b) && !capital::contribute_due(&b));
        capital::run(&b).unwrap();
        capital::contribute(&b).unwrap();
        assert!(fake.done().is_empty());
    }
    let (b, _, g) = play(Game::default(), &[raids()]);
    assert!(capital::due(&b) && !capital::contribute_due(&b), "raids alone give no Capital Gold");
    capital::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().gold, 900);
}

#[test]
fn every_attack_that_is_left_is_used() {
    let (b, _, g) = play(Game::default(), &[raids()]);
    capital::run(&b).unwrap();
    let g = g.lock().unwrap();
    assert_eq!((g.made, g.attacks, g.place), (2, 0, Place::Home));
    assert!(g.spells.len() == 6 && g.spells.iter().all(|s| on_building(*s)), "spells go on buildings, not down the grid: {:?}", g.spells);
    drop(g);
    assert!(!capital::due(&b));
    b.wait(4.0 * 3600.0).unwrap();
    assert!(capital::due(&b));
}

/// Cut out of the real map: the sword beside the number moves and sparkles, and over a window the map is darker.
#[test]
fn only_a_zero_means_that_none_is_left() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    for (name, none) in [("0", true), ("0_sparkle", true), ("5", false)] {
        let cut = Img::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/attacks_left_{name}.png"))).unwrap();
        let mut s = plain([70, 110, 170]);
        paint(&mut s, &cut, (1420, 660));
        assert_eq!(capital::none_left(&b, &core3::Frame::new(s)), none, "{name}");
    }
}

#[test]
fn without_attacks_it_does_not_come_back_every_ten_minutes() {
    // the number is there at once, or only after the districts were tried
    for late in [0, 3] {
        let (b, _, g) = play(Game { attacks: 0, red: false, late, ..Default::default() }, &[raids()]);
        capital::run(&b).unwrap();
        let end = g.lock().unwrap().clone();
        assert_eq!((end.made, end.late, end.place), (0, 0, Place::Home));
        b.wait(900.0).unwrap();
        assert!(!capital::due(&b), "{late}");
    }
}

#[test]
fn a_smaller_number_of_raids_can_be_set() {
    let (b, _, g) = play(Game::default(), &[raids(), ("CAPITAL_MAX_RAIDS", json!(1))]);
    capital::run(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.made, end.place), (1, Place::Home));
}

#[test]
fn a_spell_set_by_hand_never_goes_down_the_grid() {
    let (b, _, g) = play(Game { bare: true, attacks: 1, ..Default::default() }, &[raids(), ("CAPITAL_GRAVEYARD_SLOT", json!(2))]);
    capital::run(&b).unwrap();
    assert!(g.lock().unwrap().spells.is_empty(), "no building in sight, so it is kept");
    let (b, _, g) = play(Game { attacks: 1, ..Default::default() }, &[raids(), ("CAPITAL_GRAVEYARD_SLOT", json!(2))]);
    capital::run(&b).unwrap();
    let g = g.lock().unwrap();
    assert!(!g.spells.is_empty() && g.spells.iter().all(|s| on_building(*s)), "{:?}", g.spells);
}

#[test]
fn a_grey_attack_button_is_not_pressed() {
    let (b, fake, g) = play(Game { red: false, ..Default::default() }, &[raids()]);
    capital::run(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.made, end.place), (0, Place::Home));
    assert!(!fake.taps().iter().any(|t| near(*t, ATTACK, 20)));
    assert!(!capital::due(&b));
    b.wait(601.0).unwrap();
    assert!(capital::due(&b), "tried again after ten minutes");
    for _ in 0..2 {
        capital::run(&b).unwrap();
        b.wait(601.0).unwrap();
    }
    assert!(!capital::due(&b), "three times in a row is enough for some hours");
}

#[test]
fn the_question_is_never_answered_blindly() {
    let (b, fake, g) = play(Game { yes: false, ..Default::default() }, &[raids()]);
    // the question stays open and hides the way home
    assert!(matches!(capital::run(&b), Err(Halt::Lost(_)) | Ok(())));
    assert_eq!(g.lock().unwrap().attacks, 2);
    assert!(!fake.taps().iter().any(|t| near(*t, YES, 80)));
    assert!(!capital::due(&b));
}

#[test]
fn without_a_raid_weekend_it_flies_home() {
    let (b, _, g) = play(Game { raid: false, ..Default::default() }, &[raids()]);
    capital::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().place, Place::Home);
    b.wait(700.0).unwrap();
    assert!(!capital::due(&b), "that was no failure: next look in some hours");
}

#[test]
fn an_airship_that_does_not_fly() {
    let (b, _, _) = play(Game { broken: true, ..Default::default() }, &[raids()]);
    capital::run(&b).unwrap();
    assert!(!capital::due(&b));
    b.wait(601.0).unwrap();
    assert!(capital::due(&b));
}

#[test]
fn capital_gold_for_the_treasury() {
    let (b, _, g) = play(Game::default(), &[give()]);
    assert!(capital::contribute_due(&b) && !capital::due(&b));
    capital::contribute(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.gold, end.place), (0, Place::Home));
    assert!(!capital::contribute_due(&b));
}

#[test]
fn nothing_is_given_while_upgrades_are_open() {
    let (b, fake, g) = play(Game { line: false, ..Default::default() }, &[give()]);
    capital::contribute(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.gold, end.place), (900, Place::Home));
    assert!(!fake.taps().iter().any(|t| near(*t, TREASURY, 40) || near(*t, GIVE, 40)));
}

#[test]
fn a_grey_contribute_button_is_not_pressed() {
    let (b, fake, g) = play(Game { gold: 0, ..Default::default() }, &[give()]);
    capital::contribute(&b).unwrap();
    assert_eq!(g.lock().unwrap().place, Place::Home);
    assert!(!fake.taps().iter().any(|t| near(*t, (GIVE.0, GIVE.1 + 15), 30)));
}

#[test]
fn the_window_after_a_finished_raid() {
    let (b, _, g) = play(Game { finished: true, ..Default::default() }, &[raids()]);
    capital::run(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.made, end.attacks, end.place), (2, 0, Place::Home), "it leads to the next raid");
    let (b, _, g) = play(Game { finished: true, ..Default::default() }, &[give()]);
    capital::contribute(&b).unwrap();
    let end = g.lock().unwrap().clone();
    assert_eq!((end.gold, end.attacks, end.place), (0, 2, Place::Home), "it is closed and no raid begins");
}

#[test]
fn the_sign_does_not_move_the_airship() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let (mut free, mut signed) = (home(), home());
    put(&mut free, "capital_airship", AIRSHIP);
    put(&mut signed, "capital_airship", AIRSHIP);
    fill(&mut signed, (AIRSHIP.0 - 20, AIRSHIP.1 - 48, AIRSHIP.0 + 20, AIRSHIP.1 - 14), [40, 40, 230]);
    for screen in [free, signed] {
        let (_, at) = clan::shore::best(&b, &core3::Frame::new(screen), &clan::shore::AIRSHIP).unwrap();
        assert!(near(at, AIRSHIP, 6), "the Forge is found from here: {at:?}");
    }
}

/// Two spell cards once shared the buildings: the first took them all, and the second was spread over the grass.
#[test]
fn every_spell_card_has_all_buildings_for_itself() {
    let army = vec![(true, 5), (false, 5), (true, 8), (false, 2)];
    let (b, _, g) = play(Game { attacks: 1, army, ..Default::default() }, &[raids()]);
    capital::run(&b).unwrap();
    let g = g.lock().unwrap();
    assert!(g.spells.len() >= 11 && g.spells.iter().all(|s| on_building(*s)), "{} {:?}", g.spells.len(), g.spells);
}
