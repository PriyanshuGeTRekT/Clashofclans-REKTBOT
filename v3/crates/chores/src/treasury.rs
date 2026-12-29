//! Collect the Treasury of the Clan Castle (star bonus and war loot) when it is full enough and the storages have room.
//! The castle carries a "Request" label only at times, so its place is remembered per account.
use crate::look::{deselect, median, share};
use core3::{paths, say, Area, Bot, Frame, Pt, Res};
use imgproc::{hsv, round_even, Img};
use serde_json::{json, Map, Value};

const CHECK: f64 = 3600.0;
const RETRY: f64 = 900.0;
const LABEL_TO_CASTLE: Pt = (9, 47);
const TITLE: Area = (640, 90, 1000, 190);
const CLOSE: Pt = (1250, 142);
/// The inside of the three bars.
const BARS: [Area; 3] = [(790, 226, 1257, 262), (790, 300, 1257, 334), (790, 380, 1257, 414)];
const COLLECT: Area = (680, 590, 950, 720);
/// A full Treasury is about a third of the storages.
const SHARE: f64 = 0.35;

pub fn due(b: &Bot) -> bool {
    b.cfg().on("TREASURY_COLLECT") && b.due("treasury")
}

fn file() -> std::path::PathBuf {
    paths::data("logs/clan_castle.json")
}

fn places() -> Map<String, Value> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn remembered(b: &Bot) -> Option<Pt> {
    let v = places().get(&b.account().unwrap_or_default())?.as_array()?.iter().map(|n| n.as_f64().map(|n| n as i32)).collect::<Option<Vec<_>>>()?;
    (v.len() == 2).then(|| (v[0], v[1]))
}

fn remember(b: &Bot, at: Pt) {
    if remembered(b) == Some(at) {
        return;
    }
    let mut all = places();
    all.insert(b.account().unwrap_or_default(), json!([at.0, at.1]));
    if let Err(e) = paths::write_whole(&file(), Value::Object(all).to_string().as_bytes()) {
        say!("[TREASURY] The place of the Clan Castle could not be saved: {e}");
    }
}

/// Places of the "Request" label that stands over the Clan Castle.
pub fn labels(b: &Bot, f: &Frame) -> Vec<Pt> {
    crate::collect::spots(b, &crate::collect::village(f), "castle_request_label", 0.66)
}

pub fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "castle_treasury_title", 0.8, TITLE).is_some()
}

fn green(p: &[u8]) -> bool {
    (35..=85).contains(&p[0]) && p[1] > 110 && p[2] > 90
}

fn places_of_green(h: &Img) -> impl Iterator<Item = Pt> + '_ {
    h.d.chunks_exact(3).enumerate().filter(|(_, p)| green(p)).map(|(i, _)| ((i % h.w) as i32, (i / h.w) as i32))
}

/// How full the Treasury is, 0 to 1: gold, elixir, dark elixir.
pub fn fill(f: &Frame) -> [f64; 3] {
    BARS.map(|a| {
        let h = hsv(&f.crop(a));
        let mut rows = vec![(0, 0); h.h]; // green pixels and the end of the last one, per row
        for (x, y) in places_of_green(&h) {
            let r = &mut rows[y as usize];
            *r = (r.0 + 1, x + 1);
        }
        let ends: Vec<i32> = rows.into_iter().filter(|r| r.0 > 4).map(|r| r.1).collect();
        if ends.len() < 3 { 0.0 } else { (median(ends) / (a.2 - a.0) as f64 * 1000.0).round() / 1000.0 }
    })
}

/// The Collect button, only when it is green.
pub fn collect_button(f: &Frame) -> Option<Pt> {
    let h = hsv(&f.crop(COLLECT));
    if share(&h, green) < 0.35 {
        return None;
    }
    let (xs, ys): (Vec<i32>, Vec<i32>) = places_of_green(&h).unzip();
    Some((COLLECT.0 + median(xs) as i32, COLLECT.1 + median(ys) as i32))
}

/// Do gold and elixir fit into the storages? What happens to loot that does not fit is not known, so it stays where it is.
fn has_room(storages: [f64; 3], bars: [f64; 3]) -> bool {
    (0..2).all(|i| storages[i] + SHARE * bars[i] <= 1.0)
}

/// Select the castle and open its Treasury.
fn open(b: &Bot, village: &Frame) -> Res<Option<Frame>> {
    let mut castle: Vec<Pt> = labels(b, village).into_iter().take(3).map(|p| (p.0 + LABEL_TO_CASTLE.0, p.1 + LABEL_TO_CASTLE.1)).collect();
    if let Some(k) = remembered(b).filter(|k| castle.iter().all(|c| (c.0 - k.0).abs() >= 25 || (c.1 - k.1).abs() >= 25)) {
        castle.push(k);
    }
    for at in castle {
        b.tap(at)?;
        b.wait(1.3)?;
        let Some(button) = b.find("castle_treasury_button", 0.8, (560, 640, 1300, 780))? else {
            deselect(b, 0.7)?;
            continue;
        };
        remember(b, at);
        b.tap(button)?;
        b.wait(0.6)?;
        if b.wait_until(3.0, 0.6, |b, f| Ok(is_open(b, f).then_some(())))?.is_some() {
            b.wait(0.4)?;
            return b.grab().map(Some);
        }
        say!("[TREASURY] The Treasury window did not open");
        b.save_picture(&b.grab()?, "treasury_window");
        return Ok(None);
    }
    say!("[TREASURY] The Clan Castle was not found (it shows best while \"Request\" stands over it), looking again later");
    Ok(None)
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("treasury", RETRY);
    let village = b.grab()?;
    let storages = b.vision.storage_fill(&village);
    let Some(window) = open(b, &village)? else { return Ok(()) };
    b.later("treasury", CHECK);
    take(b, &window, storages)?;
    for _ in 0..3 {
        if !is_open(b, &b.grab()?) {
            break;
        }
        b.tap(CLOSE)?;
        b.wait(0.8)?;
    }
    deselect(b, 0.4)
}

fn take(b: &Bot, window: &Frame, storages: [f64; 3]) -> Res<()> {
    let most = |bars: [f64; 3]| bars.into_iter().fold(0.0, f64::max);
    let bars = fill(window);
    let (percent, wanted) = (round_even(100.0 * most(bars)), b.cfg().int("TREASURY_MIN_FILL"));
    if percent < wanted.max(1) {
        say!("[TREASURY] {percent} % full, collecting from {wanted} %");
        return Ok(());
    }
    if !has_room(storages, bars) {
        say!("[TREASURY] {percent} % full, but the storages have no room for it (gold {:.0}%, elixir {:.0}%)", storages[0] * 100.0, storages[1] * 100.0);
        return Ok(());
    }
    let Some(button) = collect_button(window) else {
        say!("[TREASURY] No green Collect button");
        b.save_picture(window, "treasury_collect");
        return Ok(());
    };
    b.tap(button)?;
    b.wait(1.5)?;
    let mut after = b.grab()?;
    if let Some(okay) = b.vision.find_okay(&after) {
        // a question of the Treasury lies over its window; any other Okay is not ours to press
        if !is_open(b, &after) {
            say!("[TREASURY] A window this chore does not know, left alone");
            b.save_picture(&after, "treasury_question");
            return Ok(());
        }
        b.tap(okay)?;
        b.wait(1.2)?;
        after = b.grab()?;
    }
    if is_open(b, &after) && most(fill(&after)) > most(bars) - 0.05 {
        say!("[TREASURY] Collect changed nothing");
        b.save_picture(&after, "treasury_collect");
    } else {
        say!("[TREASURY] Collected ({percent} % full)");
    }
    Ok(())
}
