//! Buy with Raid Medals at the Trader, whose tent stands beside the Super Troop barrel.
//!
//! Medals are spent only on what is ticked, only while enough of them stay, and only on a button that shows the medal
//! and the price of the card. After every purchase the medals must be lower by exactly that price; when anything looks
//! different, the bot stops buying, saves a picture and leaves the shop.
use crate::look::{best_sized, deselect, median, share};
use core3::{ocr, say, Area, Bot, Config, Frame, Pt, Res};
use imgproc::{blobs, close, hsv, in_range, outer_boxes, resize, scale, threshold, Img, Interp};
use serde_json::Value;

/// What the Trader sells for Raid Medals, spelled as in the shop.
pub const GOODS: [&str; 16] = [
    "Starry Ore", "Glowy Ore", "Shiny Ore", "Research Potion", "Pet Potion", "Hero Potion", "Power Potion", "Resource Potion",
    "Wall Ring", "Gold", "Elixir", "Dark Elixir", "Builder Gold", "Builder Elixir", "Builder Star Jar", "Clock Tower Potion",
];

const CHECK: f64 = 6.0 * 3600.0;
const RETRY: f64 = 1800.0;
/// Not found this often: look again after `CHECK` only.
const MISSES: u32 = 3;
const MAX_BUYS: usize = 24;

/// (picture, from its middle to the tent): the look depends on the scenery.
const LANDMARKS: [(&str, (f64, f64)); 4] =
    [("trader_tent_1", (0.0, 0.0)), ("trader_tent_2", (0.0, 0.0)), ("trader_barrel_1", (62.0, -52.0)), ("trader_barrel_2", (60.0, -60.0))];
const VILLAGE: Area = (90, 90, 1240, 620);
const CLOSE: Pt = (1385, 95);
const MEDALS: Area = (195, 798, 372, 838);
const LIST: Area = (440, 137, 1415, 848);
/// Left edges of the three columns; a card is 266 x 330 and its name was cut out at `NAME`.
const COLUMNS: [i32; 3] = [478, 792, 1107];
const NAME: Pt = (38, 10);
const PRICE: Area = (62, 266, 172, 306);
const MEDAL: Area = (164, 256, 236, 324);
/// Between two columns, so that it never ends as a tap on a card.
const SCROLL: (i32, i32, i32, i32, i32) = (766, 700, 766, 420, 900);
const QUESTION_CLOSE: Pt = (1126, 272);
const BUTTON: Area = (560, 470, 1040, 670);

fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(char::is_ascii_lowercase).collect()
}

/// The article a typed name means: a slip or two is fine, but it has to be clearly closer to one name than to all others.
fn article(typed: &str) -> Option<&'static str> {
    let a = letters(typed);
    let short = if a.ends_with('s') { &a[..a.len() - 1] } else { &a };
    if let Some(name) = [a.as_str(), short].iter().find_map(|f| GOODS.into_iter().find(|n| letters(n) == *f)) {
        return Some(name);
    }
    let words = |s: &str| s.split_whitespace().filter(|w| letters(w).len() >= 2).count();
    let mut ranked: Vec<(f64, &str)> = GOODS.into_iter().map(|n| {
        let c = letters(n);
        let score = if a.len() < 3 || a.len().abs_diff(c.len()) > 3 { 0.0 } else { ocr::alike(&a, &c) };
        // a word more or less is another thing, not a name with a slip
        (if score >= 0.93 || words(typed) == words(n) { score } else { 0.0 }, n)
    }).collect();
    ranked.sort_by(|x, y| y.0.total_cmp(&x.0));
    (ranked[0].0 >= 0.85 && ranked[0].0 - ranked[1].0 >= 0.05).then_some(ranked[0].1)
}

/// What may be bought. Nothing ticked buys nothing.
pub fn wanted(cfg: &Config) -> Vec<&'static str> {
    let mut out = vec![];
    for name in cfg.names("RAID_MEDALS_PICK").iter().filter_map(|n| article(n)) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// "Keep at least": None when the setting is no whole number, because then it is not known what may be spent.
fn keep(cfg: &Config) -> Option<i64> {
    match cfg.get("RAID_MEDALS_KEEP") {
        Value::Null => Some(0),
        Value::Number(n) => n.as_f64().map(|v| v.ceil() as i64),
        Value::String(s) if s.trim().is_empty() => Some(0),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }.map(|v| v.max(0))
}

pub fn due(b: &Bot) -> bool {
    let cfg = b.cfg();
    cfg.on("RAID_MEDALS_BUY") && !wanted(&cfg).is_empty() && b.due("trader")
}

// ---- reading the shop ----

/// Where to tap for the Trader, best first.
pub fn find_tent(b: &Bot, f: &Frame) -> Vec<Pt> {
    let mut found: Vec<(f32, Pt)> = vec![];
    for (key, (dx, dy)) in LANDMARKS {
        let Some(t) = b.vision.get(key) else { continue };
        for s in [1.0, 0.92, 0.86, 1.08, 1.16] {
            if let Some((h, _)) = best_sized(f, &t.img, VILLAGE, &[s], Interp::Area).filter(|h| h.0.score >= 0.78) {
                let at = |start: i32, size: i32, d: f64| (start as f64 + size as f64 / 2.0 + d * s) as i32;
                found.push((h.score, (at(h.x, h.w, dx), at(h.y, h.h, dy))));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Pt> = vec![];
    for (_, p) in found {
        if out.iter().all(|o| (o.0 - p.0).abs() > 20 || (o.1 - p.1).abs() > 20) {
            out.push(p);
        }
    }
    out.truncate(3);
    out
}

pub fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "trader_title", 0.85, (560, 50, 1060, 130)).is_some()
}

fn middle_colour(img: &Img) -> [f64; 3] {
    [0, 1, 2].map(|c| median(img.d.iter().skip(c).step_by(3).map(|&v| v as i32).collect()))
}

/// The Raid Medals tab, and is it the chosen one?
pub fn raid_tab(b: &Bot, f: &Frame) -> Option<(Pt, bool)> {
    let (x, y) = b.vision.find(f, "trader_tab", 0.8, (170, 190, 440, 480))?;
    let [blue, green, red] = middle_colour(&f.crop((x - 60, y - 26, x + 60, y - 20))).map(f64::trunc);
    Some(((x, y), green > red + 25.0 && green > blue + 60.0))
}

fn is_red(p: &[u8]) -> bool {
    p[2] > 225 && (111..170).contains(&p[1]) && (101..160).contains(&p[0])
}

/// The white or red number in a part of the shop. None when any digit can't be read.
fn number(b: &Bot, img: &Img) -> Option<i64> {
    let ink = img.d.chunks_exact(3).map(|p| if p.iter().all(|&v| v > 205) || is_red(p) { 255 } else { 0 }).collect();
    let mask = threshold(&scale(&Img { w: img.w, h: img.h, c: 1, d: ink }, 2.0, 2.0, Interp::Linear), 128, 255, 0);
    let mut boxes = outer_boxes(&mask);
    boxes.sort();
    boxes.into_iter().filter(|r| r.h >= 30 && r.w >= 8).map(|r| b.vision.digit_ui(&mask.crop_rect(r).border(4, 0)))
        .collect::<Option<String>>()?.parse().ok()
}

pub fn medals(b: &Bot, f: &Frame) -> Option<i64> {
    number(b, &f.crop(MEDALS))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: &'static str,
    pub left: i32,
    pub top: i32,
    pub price: Option<i64>,
    /// more than you have
    pub red: bool,
    pub sold_out: bool,
    /// can't be used now, for example because the storages are full
    pub grey: bool,
    /// the price is in Raid Medals
    pub medal: bool,
}

/// The cards of these names whose name and price are both in view, in the order of the shop.
pub fn cards(b: &Bot, f: &Frame, names: &[&'static str]) -> Vec<Card> {
    let mut hits = vec![];
    for name in names {
        let Some(t) = b.vision.get(&format!("deal_{}", name.to_lowercase().replace(' ', "_"))) else { continue };
        for x in COLUMNS.map(|c| c + NAME.0 - 6) {
            let area = (x, LIST.1, x + t.img.w as i32 + 12, LIST.3);
            hits.extend(f.best(&t.img, area).filter(|h| h.score >= 0.8).map(|h| (h.score, *name, h.x - NAME.0, h.y - NAME.1)));
        }
    }
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Card> = vec![];
    for (_, name, left, top) in hits {
        // another name fits this card better, the price is out of view, or this article was seen already
        if out.iter().any(|c| (left - c.left).abs() < 60 && (top - c.top).abs() < 60 || c.name == name) || top + PRICE.3 + 14 > LIST.3 {
            continue;
        }
        let part = |a: Area| f.crop((left + a.0, top + a.1, left + a.2, top + a.3));
        let price = part(PRICE);
        let [blue, _, red] = middle_colour(&part((8, 80, 20, 240)));
        out.push(Card {
            name, left, top,
            price: number(b, &price),
            red: price.d.chunks_exact(3).filter(|p| is_red(p)).count() > 60,
            // the brown board lies across the middle of the card
            sold_out: share(&hsv(&part((6, 150, 260, 240))), |p| (8..=16).contains(&p[0]) && p[1] > 190 && p[2] > 110) > 0.35,
            grey: red - blue < 12.0,
            medal: b.vision.find(f, "trader_medal", 0.8, (left + MEDAL.0, top + MEDAL.1, left + MEDAL.2, top + MEDAL.3)).is_some(),
        });
    }
    out.sort_by_key(|c| (c.top / 40, c.left));
    out
}

pub fn asks(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "trader_question", 0.85, (560, 225, 1040, 325)).is_some()
}

/// The green button of "Buy Deal?". It must show the medal and this very price.
pub fn medal_button(b: &Bot, f: &Frame, price: i64) -> Option<Pt> {
    if !asks(b, f) {
        return None;
    }
    let part = f.crop(BUTTON);
    let medal = b.vision.get("trader_medal")?.img.crop((10, 10, 42, 44)); // without the corners, which show the card
    let green = close(&in_range(&hsv(&part), &[35, 70, 110], &[85, 255, 255]), 25, 25); // with its light stripe
    blobs(&green, true).0.iter().find_map(|g| {
        let r = g.rect;
        if !(220..=400).contains(&r.w) || !(90..=170).contains(&r.h) || g.area as f64 <= 0.6 * (r.w * r.h) as f64 {
            return None;
        }
        let button = Frame::new(part.crop_rect(r));
        // the medal is that much larger here than on a card
        let (hit, _) = best_sized(&button, &medal, button.whole(), &[1.6, 1.55, 1.65, 1.5, 1.7], Interp::Cubic)?;
        let left = button.crop((0, 0, hit.x - 6, r.h));
        (hit.score >= 0.8 && left.w > 20 && number(b, &left) == Some(price))
            .then_some((BUTTON.0 + r.x + r.w / 2, BUTTON.1 + r.y + r.h / 2))
    })
}

// ---- shopping ----

fn open(b: &Bot) -> Res<Option<Frame>> {
    let village = b.grab()?;
    let places = find_tent(b, &village);
    let mut there = false;
    for &at in &places {
        b.tap(at)?;
        there = b.wait_until(4.0, 0.4, |b, f| Ok(is_open(b, f).then_some(())))?.is_some();
        if there {
            break;
        }
        deselect(b, 0.7)?;
    }
    if !there {
        if places.is_empty() {
            say!("[TRADER] The Trader was not found on this scenery");
            b.save_picture(&village, "trader_not_found");
        } else {
            say!("[TRADER] The shop did not open");
            b.save_picture(&b.grab()?, "trader_not_open");
        }
        return Ok(None);
    }
    b.wait(0.5)?;
    for _ in 0..3 {
        let f = b.grab()?;
        match raid_tab(b, &f) {
            Some((_, true)) => return Ok(Some(f)),
            Some((at, false)) => b.tap(at)?,
            None => {}
        }
        b.wait(1.0)?;
    }
    say!("[TRADER] The Raid Medals tab was not found");
    b.save_picture(&b.grab()?, "trader_tab");
    Ok(None)
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("trader", CHECK);
    let cfg = b.cfg();
    let names = wanted(&cfg);
    if !cfg.on("RAID_MEDALS_BUY") || names.is_empty() {
        return Ok(());
    }
    let Some(keep) = keep(&cfg) else {
        say!("[TRADER] \"Keep at least this many medals\" is not a number, nothing bought");
        return Ok(());
    };
    #[derive(Default)]
    struct Missed(u32);
    match open(b)? {
        None => {
            let missed = b.kept_own(|m: &mut Missed| {
                m.0 += 1;
                m.0
            });
            if missed < MISSES {
                b.later("trader", RETRY);
            }
        }
        Some(f) => {
            b.kept_own(|m: &mut Missed| m.0 = 0);
            if shop(b, &names, keep, f)? == 0 {
                say!("[TRADER] Nothing bought this time");
            }
        }
    }
    for _ in 0..4 {
        if !is_open(b, &b.grab()?) {
            break;
        }
        b.tap(CLOSE)?;
        b.wait(0.9)?;
    }
    deselect(b, 0.4)
}

/// Go down the list once and buy. How many were bought.
fn shop(b: &Bot, names: &[&'static str], keep: i64, first: Frame) -> Res<usize> {
    let Some(mut medals) = medals(b, &first) else {
        say!("[TRADER] Your medals could not be read, nothing bought");
        b.save_picture(&first, "trader_medals");
        return Ok(0);
    };
    let (mut f, mut last, mut bought) = (first, None::<Img>, 0);
    let mut missing = names.to_vec();
    for _ in 0..10 {
        for mut card in cards(b, &f, &missing) {
            missing.retain(|n| *n != card.name);
            while !(card.sold_out || card.grey || card.red) {
                let Some(price) = card.price.filter(|p| *p > 0 && card.medal) else {
                    say!("[TRADER] {}: the price could not be read, left alone", card.name);
                    break;
                };
                if medals - price < keep {
                    say!("[TRADER] {} costs {price}: {medals} medals, {keep} stay", card.name);
                    break;
                }
                if bought >= MAX_BUYS || !buy(b, &card, price, medals)? {
                    return Ok(bought);
                }
                medals -= price;
                bought += 1;
                b.wait(0.6)?;
                match cards(b, &b.grab()?, &[card.name]).into_iter().find(|c| (c.top - card.top).abs() < 40) {
                    Some(c) => card = c,
                    None => break,
                }
            }
        }
        if missing.is_empty() {
            return Ok(bought);
        }
        b.swipe(SCROLL)?;
        b.wait(1.1)?;
        f = b.grab()?;
        let view = resize(&f.crop(LIST), 120, 90, Interp::Area);
        if last.is_some_and(|l| l.absdiff(&view).mean() < 1.5) {
            break; // the end of the list
        }
        last = Some(view);
    }
    say!("[TRADER] Not in the shop now: {}", missing.join(", "));
    Ok(bought)
}

/// Buy one. False when it did not go as expected: then nothing more may be bought.
fn buy(b: &Bot, card: &Card, price: i64, before: i64) -> Res<bool> {
    let left = before - price;
    b.tap((card.left + 133, card.top + 160))?;
    b.wait(0.8)?;
    // the game asks first, or it is bought at once
    let answer = b.wait_until(4.0, 0.4, |b, f| Ok(match medal_button(b, f, price) {
        Some(at) => Some(Some(at)),
        None => (medals(b, f) == Some(left)).then_some(None),
    }))?;
    let failed = |why: String, picture: &str| -> Res<bool> {
        let f = b.grab()?;
        say!("[TRADER] {}: {why}, stopping", card.name);
        b.save_picture(&f, picture);
        if asks(b, &f) {
            b.tap(QUESTION_CLOSE)?;
            b.wait(0.8)?;
        }
        Ok(false)
    };
    let Some(button) = answer else { return failed(format!("no button with {price} medals on it"), "trader_question") };
    if let Some(at) = button {
        b.tap(at)?;
    }
    if b.wait_until(4.0, 0.4, |b, f| Ok((is_open(b, f) && medals(b, f) == Some(left)).then_some(())))?.is_none() {
        return failed(format!("the medals did not go down by {price}"), "trader_bought");
    }
    say!("[TRADER] Bought {} for {price} medals, {left} left", card.name);
    Ok(true)
}
