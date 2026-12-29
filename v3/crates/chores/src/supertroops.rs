//! Keep up to two Super Troops boosted, for dark elixir or with a Super Potion.
use crate::look::deselect;
use core3::{say, zoom, Area, Bot, Config, Frame, Pt, Res};

const EVERY: f64 = 6.0 * 3600.0;
const BADGE: Area = (650, 20, 950, 200);
const DIALOG_CROSS: Area = (1350, 20, 1470, 120);
const DIALOG_CLOSE: Pt = (1413, 68);
const WINDOW_CLOSE: Pt = (1370, 85);
const PAGES: usize = 4;

pub fn due(b: &Bot) -> bool {
    let cfg = b.cfg();
    cfg.on("SUPER_TROOP_ENABLED") && !wanted(&cfg).is_empty() && b.due("supertroops")
}

fn wanted(cfg: &Config) -> Vec<String> {
    cfg.names("SUPER_TROOPS").iter().map(|n| n.to_lowercase().replace(' ', "_")).take(2).collect()
}

fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "supertroop_window_badge", 0.8, BADGE).is_some()
}

fn is_dialog(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "supertroop_dialog_close", 0.8, DIALOG_CROSS).is_some()
}

/// Tap the barrel under its "Boost" label, or where it usually stands.
fn open(b: &Bot) -> Res<bool> {
    let label = b.find("supertroop_boost_badge", 0.8, None)?;
    b.tap(label.map_or((225, 215), |(x, y)| (x, y + 55)))?;
    b.wait(1.5)?;
    Ok(is_open(b, &b.grab()?))
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("supertroops", EVERY);
    let cfg = b.cfg();
    let mut left = wanted(&cfg);
    if left.is_empty() {
        return Ok(());
    }
    zoom::out_home(b)?;
    b.wait(0.6)?;
    if !open(b)? {
        say!("[SUPERTROOP] Super troop window did not open");
        return deselect(b, 0.4);
    }
    let mut page = 0;
    while page < PAGES && !left.is_empty() {
        let f = b.grab()?;
        let seen = left.iter().enumerate().find_map(|(i, n)| b.vision.find(&f, &format!("card_{n}"), 0.8, None).map(|at| (i, at)));
        let Some((i, at)) = seen else {
            page += 1;
            if page < PAGES {
                b.swipe((800, 800, 800, 420, 400))?;
                b.wait(0.8)?;
            }
            continue;
        };
        boost(b, &left.remove(i), at, cfg.on("SUPER_TROOP_USE_POTION"))?;
        if !is_open(b, &b.grab()?) {
            if !open(b)? {
                break;
            }
            page = 0; // the list starts at the top again
        }
    }
    for name in left {
        say!("[SUPERTROOP] {name}: card not found (no picture templates/supertroop/card_{name}.png or not unlocked)");
    }
    for _ in 0..3 {
        let f = b.grab()?;
        let at = if is_dialog(b, &f) { DIALOG_CLOSE } else if is_open(b, &f) { WINDOW_CLOSE } else { break };
        b.tap(at)?;
        b.wait(0.8)?;
    }
    Ok(())
}

fn boost(b: &Bot, name: &str, banner: Pt, potion: bool) -> Res<()> {
    b.tap((banner.0, banner.1 + 160))?;
    b.wait(1.5)?;
    let f = b.grab()?;
    if !is_dialog(b, &f) {
        say!("[SUPERTROOP] {name}: boost dialog did not open");
        return Ok(());
    }
    if potion && b.vision.find(&f, "supertroop_potion", 0.8, (740, 740, 1000, 850)).is_some() {
        b.tap((865, 785))?;
    } else if b.vision.find(&f, "supertroop_activate", 0.8, (980, 700, 1260, 850)).is_some() {
        b.tap((1120, 785))?;
    } else {
        say!("[SUPERTROOP] {name}: already boosted or not affordable");
        b.tap(DIALOG_CLOSE)?;
        return b.wait(0.8);
    }
    b.wait(1.5)?;
    let mut f = b.grab()?;
    // "Boost?" with one button; a window without this title is not answered
    let asks = |f: &Frame| b.vision.find(f, "supertroop_confirm_title", 0.8, (600, 100, 1000, 220)).is_some();
    if asks(&f) {
        b.tap(b.vision.find(&f, "supertroop_confirm_button", 0.7, (560, 580, 1020, 760)).unwrap_or((790, 665)))?;
        b.wait(1.5)?;
        f = b.grab()?;
    }
    b.save_picture(&f, &format!("supertroop_{name}"));
    if asks(&f) {
        say!("[SUPERTROOP] {name}: the boost was not accepted");
    } else {
        say!("[SUPERTROOP] {name}: boost activated");
    }
    b.tap(DIALOG_CLOSE)?;
    b.wait(0.8)
}
