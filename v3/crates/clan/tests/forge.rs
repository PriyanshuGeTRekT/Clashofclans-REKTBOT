//! The Forge in a made-up game: its cards, the question before a craft, and all that must never be pressed.
use clan::forge;
use core3::testing::*;
use core3::{points as p, Area, Bot, Img, Pt};
use imgproc::{resize, Interp};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

const WORKSHOP: Pt = (700, 420);
const CONFIRM: Pt = (806, 646);
const TABS: [Pt; 3] = [(482, 348), (637, 348), (792, 348)];
const GREEN: [u8; 3] = [40, 190, 90];
const YELLOW: [u8; 3] = [40, 190, 230];
const GREY: [u8; 3] = [110, 110, 110];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Card {
    Collect,
    /// a slot that needs a builder
    Craft,
    /// the slot of the Gold Pass
    Pass,
    Locked,
    /// finish now for gems
    Gems,
    Empty,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Home,
    Forge,
    Question(usize),
    /// a window nobody knows
    Strange,
}

#[derive(Clone)]
struct Game {
    place: Place,
    page: usize,
    cards: [[Card; 4]; 2],
    tab: usize,
    storages: [f64; 3],
    builders: char,
    /// resources there is not enough of
    dear: [bool; 3],
    no_builder: bool,
    strange: bool,
    full: bool,
    crafted: Vec<(usize, usize)>,
    collected: usize,
}

impl Default for Game {
    fn default() -> Game {
        use Card::*;
        Game { place: Place::Home, page: 0, cards: [[Collect, Pass, Craft, Gems], [Craft, Locked, Empty, Empty]], tab: 2, storages: [0.95, 1.0, 0.2],
            builders: '2', dear: [false; 3], no_builder: false, strange: false, full: false, crafted: vec![], collected: 0 }
    }
}

fn fill(s: &mut Img, a: Area, colour: [u8; 3]) {
    paint(s, &Img { w: (a.2 - a.0) as usize, h: (a.3 - a.1) as usize, c: 3, d: colour.repeat(((a.2 - a.0) * (a.3 - a.1)) as usize) }, (a.0, a.1));
}

fn card(i: usize) -> Pt {
    (290 + 330 * i as i32, 532)
}

fn button(s: &mut Img, at: Pt, colour: [u8; 3], word: &str) {
    fill(s, (at.0 - 110, at.1 - 34, at.0 + 110, at.1 + 34), colour);
    if !word.is_empty() {
        put(s, word, at);
    }
}

impl Game {
    fn village(&self) -> Img {
        let mut s = home();
        put(&mut s, "forge_building", WORKSHOP);
        let bars = [(p::LOOT_BAR_GOLD_REGION, [0, 200, 230]), (p::LOOT_BAR_ELIXIR_REGION, [230, 40, 230]), (p::LOOT_BAR_DARK_REGION, [100, 20, 80])];
        for (((x1, y1, x2, y2), colour), full) in bars.into_iter().zip(self.storages) {
            fill(&mut s, (x1, y1 - 4, x2, y2 + 4), [40; 3]);
            fill(&mut s, (x2 - ((x2 - x1) as f64 * full) as i32, y1 - 4, x2, y2 + 4), colour);
        }
        for (x, c) in [(1424, self.builders), (1464, '6')] {
            let d = Img::load(&core3::paths::app(&format!("templates/digits/battle/{c}_small.png"))).unwrap();
            let d = resize(&d, 22, 28, Interp::Area);
            for (y, px) in (0..d.h).flat_map(|y| (0..d.w).map(move |px| (y, px))).filter(|(y, px)| d.px(*px, *y)[0] > 128) {
                fill(&mut s, (x + px as i32, 678 + y as i32, x + px as i32 + 1, 679 + y as i32), [255; 3]);
            }
        }
        for i in 0..18 {
            fill(&mut s, (1458 - i / 3, 683 + i, 1460 - i / 3, 684 + i), [255; 3]);
        }
        s
    }

    fn paint(&self) -> Img {
        if self.place == Place::Home {
            return self.village();
        }
        let mut s = plain([70, 60, 60]);
        put(&mut s, "forge_title", (800, 125));
        for (i, c) in self.cards[self.page].iter().enumerate() {
            match c {
                Card::Collect => button(&mut s, card(i), GREEN, "forge_collect"),
                Card::Craft => button(&mut s, card(i), GREEN, "forge_craft"),
                Card::Pass => button(&mut s, card(i), YELLOW, "forge_craft"),
                Card::Locked => button(&mut s, card(i), GREY, "forge_craft"),
                Card::Gems => button(&mut s, card(i), GREEN, ""),
                Card::Empty => {}
            }
        }
        if let Place::Question(slot) = self.place {
            s = s.map(|v| v / 3);
            fill(&mut s, (430, 180, 1190, 700), [200, 215, 220]);
            fill(&mut s, (590, 185, 1000, 250), [70, 60, 60]);
            put(&mut s, "forge_start_title", (795, 217));
            for (i, (x, y)) in TABS.iter().enumerate() {
                fill(&mut s, (x - 60, y - 60, x + 60, y + 30), if i == self.tab { [80, 220, 180] } else { [140, 120, 110] });
            }
            let red = |r| if r { [40, 40, 240] } else { [255; 3] };
            fill(&mut s, (530, 490, 660, 510), red(self.dear[self.tab]));
            fill(&mut s, (525, 532, 550, 556), red(self.no_builder && self.cards[self.page][slot] == Card::Craft));
            button(&mut s, CONFIRM, GREEN, "forge_craft");
        }
        if self.place == Place::Strange {
            s = s.map(|v| v / 3);
            fill(&mut s, (500, 200, 1100, 700), [200, 215, 220]);
            button(&mut s, (800, 600), GREEN, "");
        }
        s
    }

    fn act(&mut self, what: &str) {
        if self.place == Place::Forge && what.starts_with("swipe") {
            self.page = what.starts_with("swipe 12") as usize;
        }
        let Some(at) = tapped(what) else { return };
        let hit = |p: Pt, by| near(at, p, by);
        self.place = match self.place {
            Place::Home if hit(WORKSHOP, 40) => Place::Forge,
            Place::Forge if hit((1450, 125), 15) => Place::Home,
            Place::Forge => {
                match (0..4).find(|i| hit(card(*i), 60)).map(|i| (i, self.cards[self.page][i])) {
                    Some((i, Card::Collect)) if !self.full => {
                        self.cards[self.page][i] = Card::Empty;
                        self.collected += 1;
                        Place::Forge
                    }
                    Some((i, Card::Craft | Card::Pass)) => {
                        self.tab = 2;
                        Place::Question(i)
                    }
                    Some((_, Card::Gems | Card::Locked)) => panic!("a button that must not be pressed"),
                    _ => Place::Forge,
                }
            }
            Place::Question(_) if hit((1160, 216), 15) => Place::Forge,
            Place::Question(slot) if hit(CONFIRM, 60) => {
                assert!(!self.dear[self.tab] && !(self.no_builder && self.cards[self.page][slot] == Card::Craft), "that would cost gems");
                self.crafted.push((slot + 10 * self.page, self.tab));
                self.cards[self.page][slot] = Card::Gems;
                if self.strange { Place::Strange } else { Place::Forge }
            }
            Place::Question(slot) => {
                self.tab = (0..3).find(|i| hit(TABS[*i], 40)).unwrap_or(self.tab);
                Place::Question(slot)
            }
            Place::Strange if hit((800, 600), 100) => panic!("an unknown green button"),
            Place::Strange if hit((1450, 125), 15) => Place::Home,
            place => place,
        };
    }
}

fn play(game: Game, settings: &[(&str, bool)]) -> (Bot, Arc<Fake>, Arc<Mutex<Game>>) {
    let first = game.paint();
    let g = Arc::new(Mutex::new(game));
    let inner = g.clone();
    let fake = Fake::new(first, move |s, what| {
        let mut g = inner.lock().unwrap();
        g.act(what);
        s.screen = g.paint();
    });
    let settings: Vec<(&str, Value)> = [("UPGRADE_WALLS", json!(false)), ("AUTO_UPGRADE_KEEP_BUILDERS", json!(0))].into_iter()
        .chain(settings.iter().map(|(k, v)| (*k, json!(v)))).collect();
    (bot(fake.clone(), &settings), fake, g)
}

fn after(game: Game, settings: &[(&str, bool)]) -> Game {
    let (b, _, g) = play(game, settings);
    forge::run(&b).unwrap();
    let g = g.lock().unwrap().clone();
    g
}

const CRAFT: (&str, bool) = ("FORGE_CRAFT", true);
const COLLECT: (&str, bool) = ("FORGE_COLLECT", true);

#[test]
fn off_means_off() {
    for settings in [vec![], vec![CRAFT, COLLECT, ("HOME_ATTACK_ONLY", true)]] {
        let (b, fake, _) = play(Game::default(), &settings);
        assert!(!forge::due(&b) && !forge::craft_due(&b));
        forge::run(&b).unwrap();
        assert!(fake.done().is_empty());
    }
}

#[test]
fn collecting_alone_makes_nothing() {
    let (b, _, g) = play(Game::default(), &[COLLECT]);
    assert!(forge::due(&b) && !forge::craft_due(&b));
    forge::run(&b).unwrap();
    let g = g.lock().unwrap();
    assert_eq!((g.collected, g.crafted.len(), g.place), (1, 0, Place::Home));
    assert!(!forge::due(&b));
    b.wait(4.0 * 3600.0).unwrap();
    assert!(forge::due(&b));
}

#[test]
fn the_fullest_storage_first_and_the_gold_pass_slot_first() {
    let g = after(Game::default(), &[CRAFT]);
    assert_eq!(g.crafted, [(1, 1), (2, 0)], "elixir in the yellow slot, gold with a builder, no dark elixir");
    assert_eq!((g.collected, g.place), (0, Place::Home));
}

#[test]
fn builders_that_are_kept_or_busy() {
    let g = after(Game { builders: '0', ..Default::default() }, &[CRAFT]);
    assert_eq!(g.crafted, [(1, 1)], "only the slot that needs no builder");
    let (b, _, g) = play(Game::default(), &[CRAFT]);
    let mut c = (*b.cfg()).clone();
    c.set("AUTO_UPGRADE_KEEP_BUILDERS", 2);
    b.set_cfg(c);
    forge::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().crafted, [(1, 1)]);
}

#[test]
fn storages_that_are_not_full_are_left_alone() {
    let (b, fake, _) = play(Game { storages: [0.8, 0.5, 0.3], ..Default::default() }, &[CRAFT]);
    forge::run(&b).unwrap();
    assert!(fake.done().is_empty(), "no way there for nothing");
    assert!(!forge::craft_due(&b));
}

#[test]
fn red_numbers_would_cost_gems() {
    let g = after(Game { dear: [false, true, false], ..Default::default() }, &[CRAFT]);
    assert_eq!(g.crafted, [(1, 0)], "not enough elixir: gold takes the slot");
    let g = after(Game { no_builder: true, ..Default::default() }, &[CRAFT]);
    assert_eq!(g.crafted, [(1, 1)]);
}

#[test]
fn walls_come_first() {
    let g = after(Game::default(), &[CRAFT, ("UPGRADE_WALLS", true)]);
    assert!(g.crafted.is_empty(), "nobody knows yet that the walls need nothing");
    let g = after(Game { storages: [1.0, 1.0, 1.0], ..Default::default() }, &[CRAFT, ("UPGRADE_WALLS", true)]);
    assert_eq!(g.crafted, [(1, 2)], "dark elixir is no use for walls");
    let (b, _, g) = play(Game::default(), &[CRAFT, ("UPGRADE_WALLS", true)]);
    b.later("walls Home gold Every", 3600.0);
    forge::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().crafted, [(1, 0)]);
}

#[test]
fn an_unknown_window_is_left() {
    let g = after(Game { strange: true, ..Default::default() }, &[CRAFT]);
    assert_eq!((g.crafted.len(), g.place), (1, Place::Home));
}

#[test]
fn no_room_for_more_capital_gold() {
    let (b, fake, g) = play(Game { full: true, ..Default::default() }, &[COLLECT]);
    forge::run(&b).unwrap();
    assert_eq!(g.lock().unwrap().place, Place::Home);
    assert_eq!(fake.taps().iter().filter(|t| near(**t, card(0), 20)).count(), 1);
}

#[test]
fn a_forge_that_is_not_found() {
    let b = bot(Fake::new(home(), |_, _| {}), &[("FORGE_COLLECT", json!(true))]);
    for _ in 0..3 {
        assert!(forge::due(&b));
        forge::run(&b).unwrap();
        assert!(!forge::due(&b));
        b.wait(601.0).unwrap();
    }
    assert!(!forge::due(&b), "after three tries it waits longer");
}
