//! A small shop that reacts to taps like the game.
mod common;
use chores::trader;
use common::*;
use core3::testing::*;
use core3::{Bot, Frame, Img};
use imgproc::{gray, resize, Interp};
use std::sync::{Arc, Mutex};

const STOCK: [(&str, i64, i64); 16] = [
    ("Starry Ore", 2, 350), ("Glowy Ore", 2, 300), ("Shiny Ore", 2, 350), ("Gold", 1, 200), ("Elixir", 1, 200), ("Dark Elixir", 1, 200),
    ("Builder Gold", 1, 165), ("Builder Elixir", 1, 165), ("Clock Tower Potion", 3, 100), ("Builder Star Jar", 3, 150), ("Power Potion", 3, 150),
    ("Hero Potion", 3, 150), ("Resource Potion", 3, 115), ("Research Potion", 0, 200), ("Pet Potion", 3, 200), ("Wall Ring", 3, 225)];
const COLUMNS: [i32; 3] = [478, 792, 1107];
const ROW: i32 = 386;

struct Shop {
    medals: i64,
    /// a tap on a card opens a question with a green button
    asks: bool,
    raid_tab: bool,
    grey: Vec<&'static str>,
    items: Vec<(&'static str, i64, i64)>,
    question_price: Option<i64>,
    coin: &'static str,
    refuses: Vec<&'static str>,
    open: bool,
    scroll: i32,
    question: Option<usize>,
    bought: Vec<&'static str>,
}

impl Default for Shop {
    fn default() -> Self {
        Shop { medals: 1473, asks: true, raid_tab: true, grey: vec![], items: STOCK.to_vec(), question_price: None, coin: "trader_medal", refuses: vec![],
            open: false, scroll: 0, question: None, bought: vec![] }
    }
}

/// The digits the bot knows, as the shop draws them.
fn number(value: i64, ink: [u8; 3], back: [u8; 3], h: usize) -> Img {
    let folder = core3::paths::app("templates/digits/ui");
    let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let glyphs: Vec<Img> = value.to_string().chars().map(|d| {
        let sample = files.iter().filter(|f| f.file_name().unwrap().to_string_lossy().starts_with(d)).filter_map(|f| Img::load(f)).map(|i| gray(&i)).find(|i| i.h >= 35).unwrap();
        resize(&sample, ((sample.w * h) as f64 / sample.h as f64).round().max(8.0) as usize, h, Interp::Area)
    }).collect();
    let mut out = Img { w: glyphs.iter().map(|g| g.w + 3).sum(), h, c: 3, d: vec![] };
    out.d = back.repeat(out.w * h);
    let mut left = 0;
    for g in glyphs {
        for y in 0..h {
            for x in 0..g.w {
                if g.at(x, y) > 110 {
                    let i = (y * out.w + left + x) * 3;
                    out.d[i..i + 3].copy_from_slice(&ink);
                }
            }
        }
        left += g.w + 3;
    }
    out
}

impl Shop {
    fn card(&self, i: usize) -> Img {
        let (name, left, price) = self.items[i];
        let back = if self.grey.contains(&name) { [205; 3] } else { [175, 200, 220] };
        let mut c = Img { w: 266, h: 330, c: 3, d: back.repeat(266 * 330) };
        paint(&mut c, &picture("trader", &format!("deal_{}", name.to_lowercase().replace(' ', "_"))), (38, 10));
        let digits = number(price, if price > self.medals { [125, 135, 245] } else { [255; 3] }, back, 22);
        paint(&mut c, &digits, (168 - digits.w as i32, 276));
        paint(&mut c, &picture("trader", "trader_medal"), (172, 264));
        if left == 0 {
            fill(&mut c, (0, 160, 266, 235), [15, 90, 165]);
        }
        c
    }

    fn draw(&self) -> Img {
        if !self.open {
            let mut s = home();
            put_colour(&mut s, "trader", "trader_tent_1", (600, 300));
            return s;
        }
        let mut s = plain([60; 3]);
        fill(&mut s, (170, 60, 1425, 865), [95, 100, 110]);
        fill(&mut s, (440, 137, 1415, 848), [230; 3]);
        if self.raid_tab {
            for i in 0..self.items.len() {
                let top = 137 + 27 + ROW * (i as i32 / 3) - self.scroll;
                if top < 848 && top + 330 > 137 {
                    let (above, c) = ((137 - top).max(0), self.card(i));
                    paint(&mut s, &c.crop((0, above, 266, (848 - top).min(330))), (COLUMNS[i % 3], top + above));
                }
            }
        }
        paint(&mut s, &picture("trader", "trader_title"), (826, 68));
        let tab = picture("trader", "trader_tab");
        if self.raid_tab {
            let p = tab.px(2, 2);
            fill(&mut s, (170, 270, 440, 340), [p[0], p[1], p[2]]);
            paint(&mut s, &tab, (215, 283));
        } else {
            // white words on the brown side of the window
            for (i, p) in tab.d.chunks_exact(3).enumerate() {
                let (x, y) = ((i % tab.w) as i32 + 215, (i / tab.w) as i32 + 283);
                let colour = if p.iter().all(|v| *v > 170) { 255 } else if p.iter().all(|v| *v < 70) { 20 } else { continue };
                fill(&mut s, (x, y, x + 1, y + 1), [colour; 3]);
            }
        }
        fill(&mut s, (190, 798, 372, 838), [50, 55, 60]);
        let digits = number(self.medals, [255; 3], [50, 55, 60], 22);
        paint(&mut s, &digits, (270 - digits.w as i32 / 2, 808));
        if let Some(q) = self.question {
            s = s.map(|v| (v as f32 * 0.55) as u8);
            fill(&mut s, (412, 215, 1184, 680), [220, 230, 230]);
            fill(&mut s, (412, 215, 1184, 330), [80, 82, 95]);
            paint(&mut s, &picture("trader", "trader_question"), (682, 250));
            fill(&mut s, (648, 506, 947, 637), [45, 205, 130]);
            let digits = number(self.question_price.unwrap_or(self.items[q].2), [255; 3], [45, 205, 130], 44);
            paint(&mut s, &digits, (816 - digits.w as i32, 545));
            paint(&mut s, &imgproc::scale(&picture("trader", self.coin), 1.6, 1.6, Interp::Cubic).crop((14, 14, 70, 72)), (834, 540));
        }
        s
    }

    fn buy(&mut self, i: usize) {
        let (name, left, price) = self.items[i];
        if left > 0 && self.medals >= price && !self.refuses.contains(&name) {
            self.items[i].1 -= 1;
            self.medals -= price;
            self.bought.push(name);
        }
    }

    fn act(&mut self, what: &str) {
        if let Some(s) = what.strip_prefix("swipe ") {
            let n: Vec<i32> = s.split(' ').map(|v| v.parse().unwrap()).collect();
            self.scroll = (self.scroll + n[1] - n[3]).clamp(0, 27 + ROW * 6 - 711);
        }
        let Some((x, y)) = tapped(what) else { return };
        if !self.open {
            self.open = near((x, y), (600, 300), 30);
        } else if let Some(q) = self.question {
            if (648..947).contains(&x) && (506..637).contains(&y) {
                self.buy(q);
                self.question = None;
            } else if near((x, y), (1126, 272), 35) {
                self.question = None;
            }
        } else if near((x, y), (1385, 95), 30) {
            self.open = false;
        } else if x < 440 && (270..340).contains(&y) {
            self.raid_tab = true;
        } else if self.raid_tab && (137..848).contains(&y) {
            for i in 0..self.items.len() {
                let (left, top) = (COLUMNS[i % 3], 137 + 27 + ROW * (i as i32 / 3) - self.scroll);
                if (left..left + 266).contains(&x) && (top..top + 330).contains(&y) && self.items[i].1 > 0 {
                    if self.asks { self.question = Some(i) } else { self.buy(i) }
                }
            }
        }
    }
}

struct Visit {
    bought: Vec<&'static str>,
    medals: i64,
    taps: Vec<(i32, i32)>,
}

fn enter(shop: Shop, settings: &[(&str, serde_json::Value)]) -> (Arc<Mutex<Shop>>, Arc<Fake>, Bot) {
    use_repo();
    let shop = Arc::new(Mutex::new(shop));
    let (inside, first) = (shop.clone(), shop.lock().unwrap().draw());
    let fake = Fake::new(first, move |s, what| {
        let mut shop = inside.lock().unwrap();
        shop.act(what);
        s.screen = shop.draw();
    });
    let b = bot(fake.clone(), settings);
    (shop, fake, b)
}

fn visit(shop: Shop, pick: &str, keep: serde_json::Value) -> Visit {
    let (shop, fake, b) = enter(shop, &[("RAID_MEDALS_BUY", true.into()), ("RAID_MEDALS_PICK", pick.into()), ("RAID_MEDALS_KEEP", keep)]);
    assert!(trader::due(&b));
    trader::run(&b).unwrap();
    assert!(!trader::due(&b));
    let s = shop.lock().unwrap();
    assert!(!s.open, "the shop stayed open");
    Visit { bought: s.bought.clone(), medals: s.medals, taps: fake.taps() }
}

const BUTTON: core3::Area = (648, 506, 947, 637);

#[test]
fn reads_every_offer() {
    let mut shop = Shop { medals: 5000, open: true, ..Default::default() };
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let mut found = std::collections::BTreeMap::new();
    for scroll in [0, 280, 560, 840, 1120, 1400, 1632] {
        shop.scroll = scroll;
        for c in trader::cards(&b, &Frame::new(shop.draw()), &trader::GOODS) {
            assert_eq!(c.sold_out, c.name == "Research Potion", "{c:?}");
            assert!(c.medal && !c.red && !c.grey, "{c:?}");
            assert_eq!(*found.entry(c.name).or_insert(c.price), c.price);
        }
    }
    assert_eq!(found, STOCK.iter().map(|s| (s.0, Some(s.2))).collect());
}

#[test]
fn buys_until_the_medals_run_out() {
    for asks in [true, false] {
        let v = visit(Shop { asks, ..Default::default() }, "Starry Ore, Glowy Ore, Shiny Ore", 0.into());
        assert_eq!(v.bought, ["Starry Ore", "Starry Ore", "Glowy Ore", "Glowy Ore"]);
    }
}

#[test]
fn buys_in_the_order_of_the_shop_and_scrolls() {
    let v = visit(Shop { medals: 5000, ..Default::default() }, "Hero Potion, Clock Tower Potion, Builder Elixir, Shiny Ore, Starry Ore, wall rings", 0.into());
    assert_eq!(v.bought, ["Starry Ore", "Starry Ore", "Shiny Ore", "Shiny Ore", "Builder Elixir", "Clock Tower Potion", "Clock Tower Potion",
        "Clock Tower Potion", "Hero Potion", "Hero Potion", "Hero Potion", "Wall Ring", "Wall Ring", "Wall Ring"]);
}

#[test]
fn keeps_the_medals_you_want_to_keep() {
    let v = visit(Shop::default(), "Starry Ore, Glowy Ore", 800.into());
    assert_eq!((v.bought, v.medals), (vec!["Starry Ore", "Glowy Ore"], 823));
    // exactly the limit may be reached, one medal less may not
    assert_eq!(visit(Shop::default(), "Starry Ore", 1123.into()).medals, 1123);
    assert_eq!(visit(Shop::default(), "Starry Ore", 1124.into()).medals, 1473);
    assert!(visit(Shop::default(), "Starry Ore", "a few".into()).bought.is_empty(), "a limit that can't be read allows nothing");
}

#[test]
fn leaves_sold_out_grey_and_too_dear_alone() {
    let mut shop = Shop { medals: 180, grey: vec!["Gold", "Builder Gold"], ..Default::default() };
    shop.items[8].1 = 0;
    let v = visit(shop, "Gold, Builder Gold, Clock Tower Potion, Research Potion, Hero Potion, Pet Potion", 0.into());
    assert_eq!(v.bought, ["Hero Potion"]);
}

#[test]
fn a_question_that_looks_different_is_not_answered() {
    let v = visit(Shop { question_price: Some(475), ..Default::default() }, "Starry Ore, Glowy Ore", 0.into());
    assert_eq!((v.bought.len(), tapped_in(&v.taps, BUTTON)), (0, 0), "another price");
    let v = visit(Shop { coin: "trader_barrel_1", ..Default::default() }, "Starry Ore", 0.into());
    assert_eq!((v.bought.len(), tapped_in(&v.taps, BUTTON)), (0, 0), "no medal on the button");
}

#[test]
fn stops_when_a_purchase_changes_nothing() {
    let v = visit(Shop { refuses: vec!["Starry Ore"], ..Default::default() }, "Starry Ore, Glowy Ore", 0.into());
    assert_eq!((v.bought.len(), tapped_in(&v.taps, BUTTON)), (0, 1));
}

#[test]
fn opens_the_raid_medals_tab_first() {
    assert_eq!(visit(Shop { raid_tab: false, medals: 400, ..Default::default() }, "Starry Ore", 0.into()).bought, ["Starry Ore"]);
}

#[test]
fn off_or_nothing_ticked_buys_nothing() {
    for settings in [
        vec![("RAID_MEDALS_PICK", "Shiny Ore".into())],
        vec![("RAID_MEDALS_BUY", true.into()), ("RAID_MEDALS_PICK", "".into())],
        vec![("RAID_MEDALS_BUY", true.into()), ("RAID_MEDALS_PICK", "Clan House Roof".into())],
    ] {
        let (_, fake, b) = enter(Shop::default(), &settings);
        assert!(!trader::due(&b));
        trader::run(&b).unwrap(); // even when it is called all the same
        assert!(fake.taps().is_empty());
    }
}

#[test]
fn names_are_understood_but_never_guessed() {
    let cfg = |pick: &str| {
        let mut c = core3::Config::default();
        c.set("RAID_MEDALS_PICK", pick);
        trader::wanted(&c)
    };
    assert_eq!(cfg("shiny ores, STARRY ORE, Shiny Ore, builder star jr"), ["Shiny Ore", "Starry Ore", "Builder Star Jar"]);
    assert!(cfg("Ore, Potion, Builder, Magic Potion").is_empty());
}

#[test]
fn looks_again_soon_a_few_times_when_the_trader_is_not_found() {
    let b = bot(Fake::new(home(), |_, _| {}), &[("RAID_MEDALS_BUY", true.into())]);
    let mut waits = vec![];
    for _ in 0..3 {
        trader::run(&b).unwrap();
        waits.push(((b.next_time("trader") - b.now()) / 600.0).round());
    }
    assert_eq!(waits, [3.0, 3.0, 36.0]);
}
