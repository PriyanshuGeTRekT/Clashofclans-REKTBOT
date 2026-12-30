//! A made-up village with a Build menu: it is painted anew for every screenshot and answers taps like the game.
#![allow(dead_code)]
use core3::testing::{home, near, paint, plain, put, tapped, use_repo, vision};
use core3::device::Device;
use core3::{config, paths, Bot, Config, Control, Img, Pt, Res, Tpl};
use imgproc::{resize, Interp};
use std::sync::{Arc, Mutex, OnceLock};

pub const GOLD: [u8; 3] = [40, 200, 235];
pub const ELIXIR: [u8; 3] = [210, 60, 190];
pub const PURPLE_RING: [u8; 3] = [120, 120, 120];
const WHITE: [u8; 3] = [255, 255, 255];
const SALMON: [u8; 3] = [130, 130, 250];

/// One row of walls.
#[derive(Clone, Debug)]
pub struct Walls {
    pub level: u32,
    pub price: i64,
    pub count: i64,
    /// buttons: (icon colour, price of one wall; under 1000 it is a number of rings and never goes up)
    pub pay: Vec<([u8; 3], i64)>,
}

pub fn walls(level: u32, price: i64, count: i64, icons: &[[u8; 3]]) -> Walls {
    Walls { level, price, count, pay: icons.iter().map(|i| (*i, price)).collect() }
}

pub struct State {
    pub now: f64,
    pub done: Vec<String>,
    pub rows: Vec<Walls>,
    /// brown rows above the walls
    pub others: usize,
    pub gold: i64,
    pub elixir: i64,
    pub builders: char,
    /// seconds the menu needs to open, None: it never does
    pub opens_in: Option<f64>,
    /// taps that get lost before one arrives
    pub lose: usize,
    /// the Okay of the question does nothing
    pub broken: bool,
    menu_from: Option<f64>,
    tab: usize,
    scroll: i32,
    selected: Option<usize>,
    more: bool,
    n: i64,
    asking: Option<([u8; 3], i64)>,
    pub bag: bool,
    pub bag_opened: usize,
    pub rings_spent: usize,
    pub menus: usize,
    pub paid: Vec<(u32, i64, [u8; 3])>,
    /// brown rows whose price is red
    pub dear: Vec<usize>,
    /// the price button of an upgrade leads to a question for gems instead
    pub gems: bool,
    /// the window has only the grey button of a magic item
    pub grey: bool,
    /// a single wall is confirmed in the big window, paid with this
    pub wall_window: Option<[u8; 3]>,
    /// that window closes the menu as well
    pub menu_closes: bool,
    window: Option<usize>,
    pub windows: usize,
    pub upgraded: Vec<i64>,
}

pub struct Village(pub Mutex<State>);

impl Village {
    pub fn new(rows: Vec<Walls>) -> Arc<Village> {
        Arc::new(Village(Mutex::new(State {
            now: 1_800_000_000.0, done: vec![], rows, others: 12, gold: 9_000_000, elixir: 9_000_000, builders: '2', opens_in: Some(0.4),
            lose: 0, broken: false, menu_from: None, tab: 1, scroll: 0, selected: None, more: false, n: 1, asking: None, bag: false,
            bag_opened: 0, rings_spent: 0, menus: 0, paid: vec![], dear: vec![], gems: false,
            grey: false, wall_window: None, menu_closes: false, window: None, windows: 0, upgraded: vec![],
        })))
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }
}

fn digits(folder: &'static str) -> Vec<(char, Img)> {
    use_repo();
    let mut v = vec![];
    for c in '0'..='9' {
        for end in ["_0", "_small", ""] {
            if let Some(t) = Tpl::load(&paths::app(&format!("templates/digits/{folder}/{c}{end}.png")), false) {
                v.push((c, t.img));
                break;
            }
        }
    }
    v
}

fn samples(folder: &'static str) -> &'static [(char, Img)] {
    static A: OnceLock<[Vec<(char, Img)>; 3]> = OnceLock::new();
    let a = A.get_or_init(|| ["cost", "ui", "battle"].map(digits));
    &a[match folder { "cost" => 0, "ui" => 1, _ => 2 }]
}

/// Letters of a black and white picture in one colour.
fn stamp(s: &mut Img, mask: &Img, at: Pt, colour: [u8; 3]) {
    for y in 0..mask.h as i32 {
        for x in 0..mask.w as i32 {
            if mask.px(x as usize, y as usize)[0] > 128 {
                let i = ((at.1 + y) as usize * s.w + (at.0 + x) as usize) * 3;
                s.d[i..i + 3].copy_from_slice(&colour);
            }
        }
    }
}

/// A number that ends at x = `right`.
pub fn number(s: &mut Img, folder: &'static str, n: i64, right: Pt, size: (usize, usize), colour: [u8; 3]) {
    let mut x = right.0;
    for c in n.to_string().chars().rev() {
        let img = &samples(folder).iter().find(|d| d.0 == c).expect("a digit").1;
        let w = if c == '1' { size.0 / 2 + 1 } else { size.0 };
        x -= w as i32;
        stamp(s, &resize(img, w, size.1, Interp::Area), (x, right.1), colour);
        x -= 2;
    }
}

pub fn block(s: &mut Img, a: (i32, i32, i32, i32), colour: [u8; 3]) {
    let (w, h) = ((a.2 - a.0) as usize, (a.3 - a.1) as usize);
    paint(s, &Img { w, h, c: 3, d: colour.repeat(w * h) }, (a.0, a.1));
}

/// Price of a brown row.
pub fn price(i: usize) -> i64 {
    20_000 + (i as i64 * 7) % 5 * 11_000 + i as i64 * 1_000
}

const ROW: i32 = 71;
const BROWN: [u8; 3] = [60, 100, 140];
const BEIGE: [u8; 3] = [170, 205, 220];
const VIEW: i32 = 690;

impl State {
    fn open(&self) -> bool {
        self.menu_from.is_some_and(|t| self.now >= t)
    }

    fn rows_total(&self) -> i32 {
        (self.others + self.rows.len()) as i32
    }

    fn end(&self) -> i32 {
        (self.rows_total() * ROW - VIEW).max(0)
    }

    fn top(&self, i: usize) -> i32 {
        90 + i as i32 * ROW - self.scroll
    }

    fn funds(&self, icon: [u8; 3]) -> i64 {
        if icon == GOLD { self.gold } else if icon == ELIXIR { self.elixir } else { i64::MAX }
    }

    /// The buttons of the selected wall: ("name", middle, icon, price).
    fn buttons(&self) -> Vec<(&'static str, Pt, Option<([u8; 3], i64)>)> {
        let Some(row) = self.selected.and_then(|i| self.rows.get(i)) else { return vec![] };
        let mut v = vec![];
        if self.more {
            v.extend([("wallui_add10", (687, 639), None), ("wallui_add1", (497, 793), None), ("wallui_remove", (497, 641), None)]);
        } else if row.count > 1 {
            v.push(("wallui_more", (497, 798), None));
        }
        for (i, (icon, price)) in row.pay.iter().enumerate() {
            let total = if *price < 1000 { *price } else { price * self.n };
            v.push(("wallui_upgrade_one", (675 + i as i32 * 173, 799), Some((*icon, total))));
        }
        v
    }

    fn paint(&self) -> Img {
        let mut s = home();
        let shift = if self.open() { 432 } else { 0 };
        for (n, y, colour) in [(self.gold, 30, GOLD), (self.elixir, 92, ELIXIR)] {
            block(&mut s, (1250 - shift, y, 1536 - shift, y + 6), colour);
            number(&mut s, "ui", n, (1519 - shift, y + 8), (14, 18), WHITE);
        }
        if !self.open() {
            for (x, c) in [(1424, self.builders), (1464, '6')] {
                let img = &samples("battle").iter().find(|d| d.0 == c).expect("a digit").1;
                stamp(&mut s, &resize(img, 22, 28, Interp::Area), (x, 678), WHITE);
            }
            for i in 0..18 {
                block(&mut s, (1458 - i / 3, 683 + i, 1460 - i / 3, 684 + i), WHITE);
            }
            put(&mut s, "magic_items", (1332, 833));
        } else {
            self.paint_menu(&mut s);
        }
        if self.bag || self.asking.is_some() || self.window.is_some() {
            s.d.iter_mut().for_each(|v| *v = (*v as u32 * 2 / 5) as u8);
        }
        if self.bag || self.window.is_some() {
            put(&mut s, "upgrade_window_close", (1413, 70));
        }
        if let Some(i) = self.window {
            block(&mut s, (200, 110, 1390, 850), [215, 220, 220]);
            block(&mut s, (990, 730, 1250, 830), if self.grey { [150; 3] } else { [60, 200, 110] });
            put(&mut s, "upgrade_confirm_label", (1121, 752));
            number(&mut s, "cost", price(i), (1180, 780), (14, 20), WHITE);
        }
        if let (Some((_, total)), Some(icon)) = (self.asking, self.big()) {
            put(&mut s, "upgrade_window_close", (1413, 70));
            block(&mut s, (200, 110, 1390, 850), [215, 220, 220]);
            block(&mut s, (990, 730, 1250, 840), [60, 200, 110]);
            put(&mut s, "upgrade_confirm_label", (1118, 752));
            number(&mut s, "cost", total, (1180, 785), (14, 20), WHITE);
            block(&mut s, (1194, 782, 1230, 818), icon);
        } else if self.asking.is_some() {
            block(&mut s, (440, 200, 1160, 680), [225, 230, 230]);
            put(&mut s, "okay_button", (970, 584));
        }
        s
    }

    fn paint_menu(&self, s: &mut Img) {
        block(s, (1175, 0, 1600, 900), [40, 40, 40]);
        for i in 0..self.rows_total() as usize {
            let top = self.top(i);
            if top + 52 < 60 || top > 798 {
                continue;
            }
            block(s, (1180, top.max(60), 1598, (top + 52).min(799)), BROWN);
            if top < 60 || top + 52 > 799 {
                continue;
            }
            if let Some(w) = i.checked_sub(self.others).and_then(|k| self.rows.get(k)) {
                put(s, "wall_upgrade", (1266, top + 12));
                let pay = w.pay.iter().find(|p| p.0 == GOLD || p.0 == ELIXIR).unwrap_or(&w.pay[0]);
                number(s, "cost", w.price, (1525, top + 28), (11, 15), if w.price > self.funds(pay.0) { SALMON } else { WHITE });
                block(s, (1535, top + 26, 1559, top + 46), pay.0);
                if self.selected == i.checked_sub(self.others) {
                    block(s, (1180, top, 1184, top + 52), WHITE);
                }
            } else {
                block(s, (1240, top + 4, 1250 + (i as i32 * 37) % 200, top + 20), WHITE);
                number(s, "cost", price(i), (1525, top + 28), (11, 15), if self.dear.contains(&i) { SALMON } else { WHITE });
            }
        }
        for (i, x) in [1180, 1284, 1391, 1498].into_iter().enumerate() {
            block(s, (x - 5, 802, x + 98, 898), if i == self.tab { [140; 3] } else { [100; 3] });
        }
        put(s, "upgrade_menu_close", (1572, 28));
        if let Some(w) = self.selected.and_then(|i| self.rows.get(i)) {
            let title = &vision().get("wallui_title").expect("title").img;
            stamp(s, title, (420, 540), [160, 225, 235]);
            let mut x = 420 + title.w as i32 + 6;
            for c in w.level.to_string().chars() {
                let img = &samples("cost").iter().find(|d| d.0 == c).expect("a digit").1;
                let wide = if c == '1' { 10 } else { 18 };
                stamp(s, &resize(img, wide, 26, Interp::Area), (x, 545), [160, 225, 235]);
                x += wide as i32 + 3;
            }
            stamp(s, &resize(&vision().get("wallui_bracket").expect("bracket").img, 9, 30, Interp::Area), (x, 543), [160, 225, 235]);
        }
        for (key, at, pay) in self.buttons() {
            put(s, key, at);
            if let Some((icon, total)) = pay {
                block(s, (at.0 - 72, at.1 - 74, at.0 + 72, at.1 - 42), BEIGE);
                number(s, "cost", total, (at.0 + 38, at.1 - 66), (10, 15), if total > self.funds(icon) { SALMON } else { WHITE });
                block(s, (at.0 + 42, at.1 - 68, at.0 + 62, at.1 - 48), icon);
            }
        }
    }

    /// The icon in the big window, when that is what asks.
    fn big(&self) -> Option<[u8; 3]> {
        self.wall_window.filter(|_| self.asking.is_some() && self.n == 1 && !self.bag)
    }

    fn tap(&mut self, at: Pt) {
        if let Some(i) = self.window {
            if near(at, (1413, 70), 25) {
                self.window = None;
            } else if near(at, (1121, 780), 60) && !self.grey {
                if self.gems {
                    return;
                }
                self.upgraded.push(price(i));
                self.builders = (self.builders as u8 - 1) as char;
                (self.window, self.menu_from) = (None, None);
            }
            return;
        }
        if self.asking.is_some() || self.bag {
            if self.bag && near(at, (1413, 70), 25) {
                self.bag = false;
            }
            if let Some((icon, total)) = self.asking.filter(|_| !self.bag) {
                let big = self.big().is_some();
                let (yes, no) = if big { ((1118, 780), (1413, 70)) } else { ((970, 584), (625, 584)) };
                let okay = near(at, yes, 40);
                if !okay && !near(at, no, 40) {
                    return;
                }
                if big && okay && self.broken {
                    return; // the window stays
                }
                if big && okay && self.menu_closes {
                    self.menu_from = None;
                }
                self.asking = None;
                let Some(i) = self.selected.filter(|_| okay && !self.broken) else { return };
                if icon == GOLD { self.gold -= total } else if icon == ELIXIR { self.elixir -= total } else { self.rings_spent += 1 }
                self.paid.push((self.rows[i].level, self.n, icon));
                self.rows[i].count -= self.n;
                if self.rows[i].count <= 0 {
                    self.rows.remove(i);
                    self.scroll = self.scroll.min(self.end());
                }
                (self.selected, self.more, self.n) = (None, false, 1);
            }
            return;
        }
        if !self.open() {
            if near(at, (1495, 800), 40) {
                self.menus += 1;
                self.menu_from = self.opens_in.map(|s| self.now + s);
            } else if near(at, (1332, 833), 45) || near(at, (1207, 838), 45) {
                self.bag = true;
                self.bag_opened += 1;
            }
            return;
        }
        if near(at, (1572, 28), 20) {
            (self.menu_from, self.selected, self.more, self.n) = (None, None, false, 1);
        } else if at.0 > 1175 && at.1 > 805 {
            self.tab = [1230, 1337, 1444, 1550].iter().position(|x| (at.0 - x).abs() < 53).unwrap_or(self.tab);
        } else if at.0 > 1175 {
            let i = (at.1 - 90 + self.scroll).div_euclid(ROW) as usize;
            if self.lose > 0 {
                self.lose -= 1;
            } else if let Some(k) = i.checked_sub(self.others).filter(|k| *k < self.rows.len()) {
                (self.selected, self.more, self.n) = (Some(k), false, 1);
            } else if i < self.others {
                (self.window, self.windows) = (Some(i), self.windows + 1);
            }
        } else if let Some((key, _, pay)) = self.buttons().into_iter().find(|b| near(at, b.1, 35)) {
            let count = self.selected.map_or(1, |i| self.rows[i].count);
            match key {
                "wallui_more" => self.more = true,
                "wallui_add10" => self.n = (self.n + 10).min(count),
                "wallui_add1" => self.n = (self.n + 1).min(count),
                "wallui_remove" => self.n = (self.n - 1).max(1),
                _ => self.asking = pay.filter(|p| p.1 <= self.funds(p.0)),
            }
        }
    }
}

impl Device for Village {
    fn screenshot(&self) -> Res<Img> {
        self.with(|s| {
            s.now += 0.05;
            Ok(s.paint())
        })
    }

    fn input(&self, commands: &str) -> Res<()> {
        self.with(|s| {
            for c in commands.split(" ; ") {
                let c = c.trim_start_matches("input ");
                s.done.push(c.into());
                if let Some(at) = tapped(c) {
                    s.tap(at);
                } else if let Some(n) = c.strip_prefix("swipe ") {
                    let n: Vec<i32> = n.split(' ').filter_map(|x| x.parse().ok()).collect();
                    if s.open() && n.len() >= 4 {
                        let far = if n.get(4).is_some_and(|ms| *ms < 200) { 3 } else { 1 };
                        s.scroll = (s.scroll + (n[1] - n[3]) * far).clamp(0, s.end());
                    }
                }
            }
        });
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

/// A running bot on any made-up device.
pub fn bot_on(dev: Arc<dyn Device>, settings: &[(&str, serde_json::Value)]) -> Bot {
    use_repo();
    let mut cfg = Config::default();
    for (k, v) in config::catalogue()["defaults"].as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    for (k, v) in settings {
        cfg.set(k, v.clone());
    }
    let ctl = Arc::new(Control::default());
    ctl.start();
    Bot::new(dev, ctl, vision(), cfg)
}

pub fn blank() -> Img {
    plain([30, 30, 30])
}
