//! When does each builder become free? The Builders tab of the Build menu lists the running upgrades with the time left.
//! It is read every half hour while somebody wants to know (phone or dashboard); nothing but the menu is tapped.
use crate::menu::{self, Tab};
use crate::{names, reading};
use chrono::TimeZone;
use core3::{ocr, paths, say, Area, Bot, Frame, Img, Rect, Res, Tpl};
use imgproc::{blobs, match_template};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

const EVERY: f64 = 1800.0;
const KEEP: f64 = 14.0 * 86400.0; // an account that was not looked at for this long is dropped
const FILE: &str = "profiles/builder_times.json";
/// Brightness limits: at the first one the letters never touch.
const WHITE: [u8; 3] = [235, 220, 205];
const UNITS: [(char, i64, i64); 4] = [('d', 86400, 100), ('h', 3600, 24), ('m', 60, 60), ('s', 1, 60)];

/// A running upgrade as the list shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct Running {
    pub title: String,
    /// seconds left
    pub left: Option<i64>,
}

/// What is known about one account.
#[derive(Clone, PartialEq, Debug)]
pub struct Times {
    /// empty: no account list, one village
    pub account: String,
    pub updated_at: f64,
    pub free: Option<i64>,
    /// (name, time it is done)
    pub items: Vec<(String, Option<f64>)>,
}

/// The running rows (upper edge, lower edge): only they have a black frame.
pub fn rows(f: &Frame) -> Vec<(i32, i32)> {
    let (y1, y2) = (menu::LIST.1, menu::LIST.3);
    let mut lines: Vec<(i32, i32)> = vec![];
    for y in y1..y2 {
        if reading::share(&f.crop((1200, y, 1540, y + 1)), |p| p.iter().all(|v| *v < 45)) > 0.9 {
            match lines.last_mut() {
                Some(l) if y - l.1 <= 1 => l.1 = y,
                _ => lines.push((y, y)),
            }
        }
    }
    let (mut out, mut i) = (vec![], 0);
    while i + 1 < lines.len() {
        let found = (34..=46).contains(&(lines[i + 1].0 - lines[i].1));
        if found {
            out.push((lines[i].0, lines[i + 1].1));
        }
        i += if found { 2 } else { 1 };
    }
    out
}

fn samples() -> &'static [(char, Img)] {
    static S: OnceLock<Vec<(char, Img)>> = OnceLock::new();
    S.get_or_init(|| std::fs::read_dir(paths::app("templates/digits/time")).into_iter().flatten().flatten().filter_map(|e| {
        let t = Tpl::load(&e.path(), false)?;
        Some((t.name.chars().next()?, t.img.crop((1, 1, 15, 15))))
    }).collect())
}

/// One letter with its soft edge on an even ground, without its neighbours. All letters have one size, nothing is scaled.
fn letter(white: &Img, r: Rect) -> Option<char> {
    let mut patch = Img { w: 16, h: 16, c: 1, d: vec![60; 256] };
    let (top, left) = (1 + (r.y == 0) as i32, 1 + (r.x == 0) as i32);
    let part = white.crop(((r.x - 1).max(0), (r.y - 1).max(0), r.x + r.w + 1, r.y + r.h + 1));
    for y in 0..part.h.min(15).min(16 - top as usize) {
        for x in 0..part.w.min(15).min(16 - left as usize) {
            patch.d[(y + top as usize) * 16 + x + left as usize] = part.at(x, y);
        }
    }
    let best = samples().iter().map(|(c, s)| (*c, match_template(&patch, s).d.into_iter().fold(0.0, f32::max)))
        .fold(('?', 0.0), |a, b| if b.1 > a.1 { b } else { a });
    (best.1 >= 0.85).then_some(best.0)
}

/// Seconds of "3d21h", "18h5m", "40m0s" or "5d"; None for what the game never shows.
pub fn parse_time(text: &str) -> Option<i64> {
    let mut parts: Vec<(usize, i64)> = vec![];
    let mut number = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let unit = UNITS.iter().position(|u| u.0 == c)?;
        let n: i64 = number.parse().ok()?;
        if number.len() > 2 || (number.len() == 2 && number.starts_with('0')) || n >= UNITS[unit].2 {
            return None;
        }
        parts.push((unit, n));
        number.clear();
    }
    let good = number.is_empty() && match parts[..] {
        [_] => true,
        [(a, n), (b, _)] => n > 0 && b == a + 1,
        _ => false,
    };
    good.then(|| parts.iter().map(|(u, n)| n * UNITS[*u].1).sum())
}

/// The letters at one brightness limit, '?' for every piece that is not a whole letter.
fn letters_at(white: &Img, limit: u8) -> String {
    let mask = Img { d: white.d.iter().map(|v| if *v > limit { 255 } else { 0 }).collect(), ..white.clone() };
    let mut boxes: Vec<Rect> = blobs(&mask, false).0.into_iter().filter(|b| b.area >= 3).map(|b| b.rect).collect();
    boxes.sort_by_key(|r| (r.x, r.y));
    // a helper's picture ends just left of the longest times: a tall piece close to the next letter is a letter
    let picture = |i: usize| {
        let r = boxes[i];
        let is_letter = r.y <= 9 && r.h >= 8 && boxes.get(i + 1).is_some_and(|n| n.x - (r.x + r.w) <= 4);
        r.x + r.w <= 8 && !is_letter
    };
    let first = (0..boxes.len()).find(|i| !picture(*i)).unwrap_or(boxes.len());
    let mut text = String::new();
    for (i, r) in boxes.iter().enumerate().skip(first) {
        if i > first && r.x - (boxes[i - 1].x + boxes[i - 1].w) > 9 {
            text.push('?'); // a letter is missing in between
        }
        let whole = (8..=13).contains(&r.h) && (3..=9).contains(&r.y) && r.w >= 3;
        text.push(if whole { letter(white, *r).unwrap_or('?') } else { '?' });
    }
    text
}

/// Time left on a running row. Better none than a wrong one: the brightness limits must not contradict each other.
pub fn time_left(f: &Frame, row: (i32, i32)) -> Option<i64> {
    let img = f.crop((1488, row.0 + 8, 1566, row.1 - 7));
    let white = Img { w: img.w, h: img.h, c: 1, d: img.d.chunks_exact(3).map(|p| p[0].min(p[1]).min(p[2])).collect() };
    let mut found: Vec<i64> = WHITE.iter().filter_map(|l| parse_time(&letters_at(&white, *l))).collect();
    found.dedup();
    if found.len() == 1 { found.pop() } else { None }
}

/// The game's spelling of a name as the text reader saw it ("ARCHeRQueen").
fn known_name(text: &str) -> Option<&'static str> {
    let t = names::letters(text);
    if t.len() < 3 {
        return None;
    }
    let mut list: Vec<(f64, &str)> = names::all(names::BUILDINGS).into_iter().chain(["Wall"]).map(|n| (ocr::alike(&t, &names::letters(n)), n)).collect();
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (best, second) = (list[0], list[1]);
    (best.0 >= 0.8 && best.0 - second.0 >= 0.05 && t.len().abs_diff(names::letters(best.1).len()) <= 2).then_some(best.1)
}

fn title(f: &Frame, row: (i32, i32)) -> String {
    let area: Area = (1185, row.0 + 4, 1440, row.1 - 4);
    let mut first = String::new();
    for (value, colour) in [(190, 90), (220, 70)] {
        let text = ocr::text(&reading::bright(f, area, value, colour, 1.0, 8), 7, &[]);
        if let Some(n) = known_name(&text) {
            return n.into();
        }
        if first.is_empty() {
            first = text.split_whitespace().map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
            }).collect::<Vec<_>>().join(" ");
        }
    }
    if first.chars().filter(|c| c.is_alphabetic()).count() >= 3 { first } else { String::new() }
}

pub fn read(f: &Frame) -> Vec<Running> {
    rows(f).into_iter().map(|r| Running { title: title(f, r), left: time_left(f, r) }).collect()
}

fn load() -> Map<String, Value> {
    std::fs::read_to_string(paths::data(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn account(b: &Bot) -> String {
    b.account().unwrap_or_default()
}

#[derive(Default)]
struct Wanted(f64);

/// Somebody looks at the times on the phone or the dashboard: keep them fresh for the next day.
pub fn want(b: &Bot) {
    let until = b.now() + 86400.0;
    b.kept::<Wanted, _>(|w| w.0 = until);
}

/// `changed`: an upgrade was started just now, so the list is out of date.
pub fn due(b: &Bot, changed: bool) -> bool {
    let (cfg, now) = (b.cfg(), b.now());
    let wanted = (cfg.on("SMART_TELEGRAM_ENABLED") && !cfg.text("SMART_TELEGRAM_TOKEN").is_empty()) || b.kept::<Wanted, _>(|w| w.0 > now);
    wanted && (changed || b.due("builder times"))
}

/// Read the times of the village that is open. Call it on the home village.
pub fn run(b: &Bot) -> Res<()> {
    b.later("builder times", EVERY);
    let name = account(b);
    let now = b.now();
    let running_before = list_all().iter().any(|t| t.account == name && t.items.iter().any(|i| i.1.is_some_and(|t| t > now)));
    let free = b.vision.builders_free(&b.grab()?);
    let Some(mut f) = menu::open(b, Tab::Builders)? else {
        say!("[BUILDERS] The Builders tab did not open: keeping the last list");
        return Ok(());
    };
    let mut items = read(&f);
    let readable = |v: &[Running]| (v.iter().filter(|i| i.left.is_some()).count(), v.len());
    if readable(&items).0 < items.len() || (items.is_empty() && (free == Some(0) || running_before)) {
        b.wait(1.2)?;
        f = b.grab()?;
        let again = if menu::is_open(b, &f) { read(&f) } else { vec![] };
        if readable(&again) >= readable(&items) {
            items = again;
        }
    }
    menu::close(b)?;
    if items.is_empty() && free == Some(0) {
        say!("[BUILDERS] All builders are busy, but no running upgrade was found: keeping the last list");
        return Ok(());
    }
    let now = b.now();
    let mut all = load();
    all.retain(|_, v| now - v["updated_at"].as_f64().unwrap_or(0.0) < KEEP);
    // the game cuts off ("1d 19h" is anything up to 20 hours): the middle is the best guess
    let done_at = |left: i64| (now + left as f64 + if left >= 86400 { 1800.0 } else { 30.0 }) as i64;
    all.insert(name, json!({"updated_at": now as i64, "free": free, "items": items.iter()
        .map(|i| json!({"title": i.title, "finish_at": i.left.map(done_at)})).collect::<Vec<_>>()}));
    if let Err(e) = paths::write_whole(&paths::data(FILE), Value::Object(all).to_string().as_bytes()) {
        say!("[BUILDERS] Could not save the builder times: {e}");
    }
    say!("[BUILDERS] {} running upgrade(s) read{}", items.len(), free.map(|n| format!(", {n} builder(s) free")).unwrap_or_default());
    Ok(())
}

fn list_all() -> Vec<Times> {
    load().into_iter().map(|(account, v)| Times {
        account,
        updated_at: v["updated_at"].as_f64().unwrap_or(0.0),
        free: v["free"].as_i64(),
        items: v["items"].as_array().into_iter().flatten()
            .map(|i| (i["title"].as_str().unwrap_or("").to_string(), i["finish_at"].as_f64())).collect(),
    }).collect()
}

/// The accounts with their times: those of the account list first, then others whose settings still exist. One that was
/// not read yet has `updated_at` 0. Works while no bot runs.
pub fn list() -> Vec<Times> {
    let mut known = list_all();
    let playing = core3::config::accounts();
    let mut out: Vec<Times> = vec![];
    for name in &playing {
        let at = known.iter().position(|t| &t.account == name);
        out.push(at.map(|i| known.remove(i)).unwrap_or(Times { account: name.clone(), updated_at: 0.0, free: None, items: vec![] }));
    }
    known.retain(|t| if t.account.is_empty() { playing.is_empty() } else { paths::data("profiles").join(&t.account).is_dir() });
    out.extend(known);
    out
}

fn duration(seconds: f64) -> String {
    let s = seconds as i64;
    match (s / 86400, s % 86400 / 3600, s % 3600 / 60) {
        (0, 0, m) => format!("{m}m"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, h, _) => format!("{d}d {h}h"),
    }
}

/// The answer to "/builders" for one account.
pub fn text(t: &Times, now: f64) -> String {
    let title = if t.account.is_empty() { "Builders".into() } else { format!("Builders of {}", t.account) };
    if t.updated_at <= 0.0 {
        return format!("{title}: nothing read yet. The bot looks every 30 minutes, when it is in that home village.");
    }
    let age = now - t.updated_at;
    let mut out = vec![
        format!("{title}, read {}", if age < 60.0 { "just now".into() } else { format!("{} ago", duration(age)) }),
        format!("Free then: {}", t.free.map_or("not readable".into(), |n| n.to_string())),
    ];
    let mut items = t.items.clone();
    items.sort_by(|a, b| a.1.unwrap_or(f64::MAX).total_cmp(&b.1.unwrap_or(f64::MAX)));
    for (name, at) in items {
        let name = if name.is_empty() { "(name not read)".into() } else { name };
        out.push(match at {
            None => format!("- {name}: time not read"),
            Some(at) if at <= now => format!("- {name}: finished"),
            Some(at) => {
                let when = chrono::Local.timestamp_opt(at as i64, 0).single().map(|d| d.format("%d.%m. %H:%M").to_string()).unwrap_or_default();
                format!("- {name}: {} left (about {when})", duration(at - now))
            }
        });
    }
    out.join("\n")
}
