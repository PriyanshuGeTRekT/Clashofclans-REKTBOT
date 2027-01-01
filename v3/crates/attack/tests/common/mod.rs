//! A made-up battle: a bar with cards that can be chosen and dropped, places the game refuses, reward windows, an end.
#![allow(dead_code)]
use core3::testing::{self, paint, plain, put, tapped};
use core3::{config, device::Device, paths, Bot, Config, Control, Img, Pt, Res};
use std::sync::{Arc, Mutex, OnceLock};

pub const GRASS: [u8; 3] = [60, 160, 110];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Bar,
    /// a hero or a machine on the map, his ability ready
    Out,
    Used,
}

#[derive(Clone, Debug)]
pub struct Card {
    /// picture name, or "new_troop" / "new_spell" for a card without a picture
    pub name: &'static str,
    pub n: i64,
    pub state: State,
}

pub fn card(name: &'static str, n: i64) -> Card {
    Card { name, n, state: State::Bar }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Menu,
    Battle,
    Result,
    /// a card after the battle: this many taps until it is open
    Gift(usize),
    Village,
}

pub struct World {
    pub now: f64,
    pub place: Place,
    pub cards: Vec<Card>,
    pub chosen: Option<usize>,
    pub reward: bool,
    /// (time, what turns up): a window, then this card at the start of the bar
    pub reward_at: Option<(f64, Card)>,
    pub ends_at: f64,
    /// the user leaves the battle
    pub village_at: Option<f64>,
    /// does the game take this card here?
    pub accept: Box<dyn Fn(&str, Pt) -> bool + Send>,
    /// (time, card, place) of every drop that went in
    pub drops: Vec<(f64, String, Pt)>,
    pub refused: Vec<(String, Pt)>,
    pub abilities: Vec<(f64, String)>,
    pub done: Vec<String>,
    pub shots: usize,
    /// what every other tap does
    pub other: Box<dyn FnMut(&mut Stage, Pt) + Send>,
    pub stage: Stage,
    /// (from, damage in percent, stars): the red button and these can be read
    pub shown: Option<(f64, i64, i32)>,
    /// the game asks whether to end the battle
    pub asks: bool,
    /// nothing moves on the screen
    pub frozen: bool,
    /// cards the battle gives: then the result has Claim Reward instead of Return Home
    pub gifts: usize,
    map: Img,
    screen: Option<Img>,
}

/// Screens outside a battle.
#[derive(Default)]
pub struct Stage {
    pub screen: Option<Img>,
    pub start_battle: bool,
    pub step: usize,
}

pub struct Game(pub Mutex<World>);

pub const START: f64 = 1_800_000_000.0;

pub fn battle_map() -> Img {
    let mut s = plain(GRASS);
    put(&mut s, "end_battle", (115, 668));
    s
}

impl Game {
    pub fn new(cards: Vec<Card>) -> Arc<Game> {
        testing::vision();
        Arc::new(Game(Mutex::new(World {
            now: START, place: Place::Battle, cards, chosen: None, reward: false, reward_at: None, ends_at: START + 90.0, village_at: None,
            accept: Box::new(|_, _| true), drops: vec![], refused: vec![], abilities: vec![], done: vec![], shots: 0,
            other: Box::new(|_, _| {}), stage: Stage::default(), shown: None, asks: false, frozen: false, gifts: 0, map: battle_map(), screen: None,
        })))
    }

    pub fn with(self: Arc<Game>, change: impl FnOnce(&mut World)) -> Arc<Game> {
        change(&mut self.0.lock().unwrap());
        self
    }

    pub fn bot(self: &Arc<Game>, settings: &[(&str, serde_json::Value)]) -> Bot {
        let mut c = Config::default();
        for (k, v) in config::catalogue()["defaults"].as_object().unwrap() {
            c.set(k, v.clone());
        }
        for (k, v) in settings {
            c.set(k, v.clone());
        }
        let ctl = Arc::new(Control::default());
        ctl.start();
        Bot::new(self.clone(), ctl, testing::vision(), c)
    }

    pub fn see<R>(&self, f: impl FnOnce(&World) -> R) -> R {
        f(&self.0.lock().unwrap())
    }

    /// Drops of a card that went in.
    pub fn dropped(&self, name: &str) -> Vec<(f64, Pt)> {
        self.see(|w| w.drops.iter().filter(|d| d.1 == name).map(|d| (d.0, d.2)).collect())
    }

    pub fn left(&self) -> Vec<String> {
        self.see(|w| w.cards.iter().filter(|c| if c.name.starts_with("hero") || c.name.starts_with("siege") { c.state == State::Bar } else { c.n > 0 })
            .map(|c| c.name.to_string()).collect())
    }
}

fn x_of(i: usize) -> i32 {
    100 + 121 * i as i32
}

pub fn fill(s: &mut Img, a: (i32, i32, i32, i32), c: [u8; 3]) {
    for y in a.1.max(0)..a.3.min(s.h as i32) {
        for x in a.0.max(0)..a.2.min(s.w as i32) {
            let i = (y as usize * s.w + x as usize) * 3;
            s.d[i..i + 3].copy_from_slice(&c);
        }
    }
}

/// A white number, `h` px high. Its left edge is at `x`.
pub fn number(s: &mut Img, text: &str, x: i32, y: i32, h: usize) {
    let mut at = x;
    for c in text.chars() {
        let Some(d) = c.to_digit(10) else {
            fill(s, (at, y - 1, at + 4, y + h as i32 + 1), [255; 3]);
            at += 9;
            continue;
        };
        let d = digit(d as usize);
        let d = imgproc::resize(d, d.w * h / d.h, h, imgproc::Interp::Linear);
        for (i, v) in d.d.iter().enumerate() {
            if *v > 127 {
                let (px, py) = (at + (i % d.w) as i32, y + (i / d.w) as i32);
                fill(s, (px, py, px + 1, py + 1), [255; 3]);
            }
        }
        at += d.w as i32 + 4;
    }
}

fn digit(d: usize) -> &'static Img {
    static D: OnceLock<Vec<Img>> = OnceLock::new();
    &D.get_or_init(|| (0..10).map(|d| {
        let dir = std::fs::read_dir(paths::app("templates/digits/ui")).unwrap();
        let p = dir.flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with(&d.to_string())).unwrap();
        let g = imgproc::gray(&Img::load(&p).unwrap());
        imgproc::threshold(&imgproc::resize(&g, g.w * 18 / g.h, 18, imgproc::Interp::Area), 140, 255, 0)
    }).collect())[d]
}

pub fn draw_card(s: &mut Img, c: &Card, x: i32) {
    let kind = c.name.split('_').next().unwrap();
    let spell = c.name.contains("spell");
    let single = kind == "hero" || kind == "siege";
    let empty = !single && c.n <= 0;
    fill(s, (x - 56, 741, x + 56, 892), [15, 15, 15]);
    fill(s, (x - 54, 745, x + 54, 887), if empty { [90, 90, 90] } else { [60, 120, 200] });
    if empty {
        return;
    }
    let head = match kind {
        "hero" => [120, 20, 45],
        "siege" => [200, 180, 60],
        _ if spell => [220, 90, 125],
        _ => [220, 130, 50],
    };
    fill(s, (x - 54, 744, x + 54, 776), head);
    let group = testing::vision().group("tabs");
    match group.get(c.name) {
        Some(t) => paint(s, &t.img, (x - t.img.w as i32 / 2, 811 - t.img.h as i32 / 2)),
        None => fill(s, (x - 40, 785, x + 40, 840), [40, 90, 30]),
    }
    fill(s, (x - 54, 880, x + 54, 887), [60, 120, 200]);
    fill(s, (x - 54, 888, x + 54, 892), [15, 15, 15]);
    if !single {
        let text = c.n.to_string();
        let w: i32 = text.bytes().map(|b| digit((b - b'0') as usize).w as i32 + 3).sum();
        let mut at = x + 48 - w;
        for i in 0..11 {
            // the x before the number
            fill(s, (at - 15 + i, 757 + i, at - 12 + i, 759 + i), [255; 3]);
            fill(s, (at - 5 - i, 757 + i, at - 2 - i, 759 + i), [255; 3]);
        }
        for b in text.bytes() {
            let d = digit((b - b'0') as usize);
            for y in 0..d.h {
                for px in 0..d.w {
                    if d.at(px, y) > 0 {
                        fill(s, (at + px as i32, 751 + y as i32, at + px as i32 + 1, 752 + y as i32), [255; 3]);
                    }
                }
            }
            at += d.w as i32 + 3;
        }
    }
    if c.state != State::Bar && kind != "siege" {
        // raised: the frame reaches higher, with a health bar inside
        fill(s, (x - 56, 714, x + 56, 750), [60, 120, 200]);
        let side = if c.state == State::Out { [120, 12, 41] } else { [40, 40, 40] };
        fill(s, (x - 54, 714, x - 48, 890), side);
        fill(s, (x + 48, 714, x + 54, 890), side);
        fill(s, (x - 43, 716, x + 20, 730), [20, 230, 20]);
        fill(s, (x - 47, 882, x + 47, 890), if c.state == State::Out { [160, 60, 90] } else { [40, 40, 40] });
    }
    if c.state != State::Bar && kind == "siege" {
        fill(s, (x - 56, 728, x + 56, 754), head);
    }
}

pub fn result_screen(stars: usize) -> Img {
    let mut s = plain([40, 40, 40]);
    put(&mut s, "return_home", (807, 770));
    for (x, y) in core3::points::BATTLE_STAR_POINTS.into_iter().take(stars) {
        fill(&mut s, (x - 25, y - 25, x + 25, y + 25), [230, 230, 230]);
    }
    s
}

/// The button of the update of December 2026: smaller, with a card on it.
pub fn gift_result() -> Img {
    let mut s = plain([40, 40, 40]);
    fill(&mut s, (660, 732, 942, 815), [50, 210, 130]);
    put(&mut s, "claim_text", (825, 774));
    s
}

impl World {
    fn update(&mut self) {
        if self.stage.start_battle {
            self.stage.start_battle = false;
            self.stage.screen = None;
            self.place = Place::Battle;
            self.ends_at = self.now + 90.0;
        }
        if self.place == Place::Battle {
            if self.village_at.is_some_and(|t| self.now >= t) {
                self.place = Place::Village;
                self.screen = None;
            } else if self.now >= self.ends_at {
                self.place = Place::Result;
                self.screen = None;
            } else if self.reward_at.as_ref().is_some_and(|r| self.now >= r.0) && !self.reward {
                self.reward = true;
                self.screen = None;
            }
        }
    }

    pub fn draw(&self) -> Img {
        match self.place {
            Place::Menu => self.stage.screen.clone().expect("a screen"),
            Place::Result if self.gifts > 0 => gift_result(),
            Place::Result => result_screen(2),
            Place::Gift(0) => {
                let mut s = plain([30, 60, 90]);
                fill(&mut s, (710, 750, 950, 810), [60, 210, 130]);
                put(&mut s, "card_continue", (830, 780));
                s
            }
            Place::Gift(_) => {
                let mut s = plain([30, 60, 90]);
                put(&mut s, "card_screen", (820, 420));
                s
            }
            Place::Village => testing::home(),
            Place::Battle => {
                let mut s = self.map.clone();
                fill(&mut s, (0, 735, 1600, 900), [30, 60, 40]);
                for (i, c) in self.cards.iter().enumerate() {
                    draw_card(&mut s, c, x_of(i));
                }
                if self.reward {
                    put(&mut s, "pick_battle_reward", (800, 196));
                }
                if let Some((from, damage, stars)) = self.shown {
                    put(&mut s, "battle_surrender_button", (115, 668));
                    let on = self.now >= from;
                    number(&mut s, &(if on { damage } else { 0 }).to_string(), 1480, 662, 28);
                    for i in 0..if on { stars } else { 0 } {
                        put(&mut s, "battle_star_earned", (1230 + 70 * i, 670));
                    }
                }
                if self.asks {
                    put(&mut s, "battle_end_okay", (960, 600));
                }
                s
            }
        }
    }

    pub fn paint_map(&mut self, f: impl FnOnce(&mut Img)) {
        f(&mut self.map);
        self.screen = None;
    }

    fn tap(&mut self, p: Pt) {
        self.screen = None;
        match self.place {
            Place::Battle if self.asks => if testing::near(p, (960, 600), 30) { self.ends_at = self.now },
            Place::Menu => (self.other)(&mut self.stage, p),
            Place::Result if self.gifts > 0 => if testing::near(p, (801, 773), 130) { self.place = Place::Gift(3) },
            Place::Result => if testing::near(p, (807, 770), 60) { self.place = Place::Village },
            Place::Gift(0) => if testing::near(p, (830, 780), 40) {
                self.gifts -= 1;
                self.place = if self.gifts > 0 { Place::Gift(3) } else { Place::Village };
            },
            Place::Gift(n) => self.place = Place::Gift(n - 1),
            Place::Village => self.done.push(format!("tap on the village {p:?}")),
            Place::Battle if self.reward => {
                if testing::near(p, core3::points::PICK_BATTLE_REWARD_TAP, 10) {
                    self.reward = false;
                    self.chosen = None;
                    self.cards.insert(0, self.reward_at.take().unwrap().1);
                } else {
                    self.done.push(format!("tap on the reward window {p:?}"));
                }
            }
            Place::Battle if p.1 > 712 => {
                let Some(i) = (0..self.cards.len()).find(|i| (x_of(*i) - p.0).abs() < 56) else { return };
                let c = &mut self.cards[i];
                if c.state == State::Out {
                    c.state = State::Used;
                    self.abilities.push((self.now, c.name.into()));
                } else {
                    self.chosen = Some(i);
                }
            }
            Place::Battle => {
                if testing::near(p, (115, 668), 40) {
                    self.done.push("end battle".into());
                    self.asks = self.shown.is_some();
                    return;
                }
                let Some(i) = self.chosen else { return };
                let single = self.cards[i].name.starts_with("hero") || self.cards[i].name.starts_with("siege");
                if (single && self.cards[i].state != State::Bar) || (!single && self.cards[i].n <= 0) {
                    return;
                }
                let name = self.cards[i].name;
                if !(self.accept)(name, p) {
                    self.refused.push((name.into(), p));
                    return;
                }
                self.drops.push((self.now, name.into(), p));
                if single { self.cards[i].state = State::Out } else { self.cards[i].n -= 1 }
            }
        }
    }
}

impl Device for Game {
    fn screenshot(&self) -> Res<Img> {
        let mut w = self.0.lock().unwrap();
        w.now += 0.15;
        w.shots += 1;
        w.update();
        if w.screen.is_none() || w.shown.is_some() {
            w.screen = Some(w.draw());
        }
        let mut s = w.screen.clone().unwrap();
        if w.place == Place::Battle && !w.frozen {
            // smoke
            let x = 300 + ((w.now - START) * 37.0) as i32 % 900;
            fill(&mut s, (x, 250, x + 150, 400), [215, 215, 215]);
        }
        Ok(s)
    }

    fn input(&self, commands: &str) -> Res<()> {
        let mut w = self.0.lock().unwrap();
        for c in commands.split(" ; ") {
            if let Some(s) = c.strip_prefix("sleep ") {
                w.now += s.parse::<f64>().unwrap();
                continue;
            }
            w.now += 0.05;
            w.update();
            let what = c.trim_start_matches("input ").to_string();
            w.done.push(what.clone());
            if let Some(p) = tapped(&what) {
                w.tap(p);
            }
        }
        Ok(())
    }

    fn shell(&self, command: &str) -> String {
        if command.starts_with("pidof") { "1234".into() } else { String::new() }
    }

    fn pinch(&self, _: [Pt; 2], _: [Pt; 2], _: i32) -> bool {
        self.0.lock().unwrap().done.push("pinch".into());
        true
    }

    fn drag(&self, _: Pt, _: Pt, _: f64) -> bool {
        true
    }

    fn now(&self) -> f64 {
        self.0.lock().unwrap().now
    }

    fn wait(&self, seconds: f64) {
        let mut w = self.0.lock().unwrap();
        w.now += seconds.max(0.001);
        w.update();
    }
}
