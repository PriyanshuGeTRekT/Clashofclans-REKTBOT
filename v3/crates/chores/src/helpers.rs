//! Send the Builder's Apprentice and the Lab Assistant of the Helper Hut to the longest upgrade.
use crate::look::{close_cross, deselect, green_buttons};
use core3::{say, zoom, Area, Bot, Frame, Pt, Res};
use serde_json::Value;

const BAR: Area = (300, 600, 1300, 800);
const CROSS: Area = (1300, 20, 1480, 130);
pub const ASSIGN: Area = (900, 150, 1500, 800);
pub const CONFIRM: Area = (500, 500, 1100, 800);

pub fn due(b: &Bot) -> bool {
    b.cfg().on("HELPER_HUT_ENABLED") && b.due("helpers")
}

fn hut(b: &Bot) -> Res<Option<Pt>> {
    if let Value::Array(a) = b.cfg().get("HELPER_HUT_POS") {
        if let [Some(x), Some(y)] = a.iter().map(Value::as_f64).collect::<Vec<_>>()[..] {
            return Ok(Some((x as i32, y as i32)));
        }
    }
    b.find("helperhut_building", 0.8, None)
}

/// The green buttons in a part of the helper's window, top to bottom.
pub fn buttons(f: &Frame, area: Area) -> Vec<Pt> {
    green_buttons(f, area, [35, 110, 110], 90..=320, 36..=110)
}

/// Select the hut. The screen with its row of helpers, None when something else was there.
fn select(b: &Bot, hut: Pt) -> Res<Option<Frame>> {
    b.tap(hut)?;
    b.wait(1.2)?;
    let f = b.grab()?;
    if b.vision.find(&f, "helperhut_title", 0.8, (600, 560, 1000, 640)).is_some() {
        return Ok(Some(f));
    }
    say!("[HELPER] The tap did not open the Helper Hut");
    b.save_picture(&f, "helper_bar");
    deselect(b, 0.4)?;
    Ok(None)
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("helpers", (2.0 + 2.0 * fastrand::f64()) * 3600.0);
    let cfg = b.cfg();
    let wanted: Vec<_> = [("builder", "HELPER_APPRENTICE", "helperhut_bar_builder"), ("lab", "HELPER_LAB_ASSISTANT", "helperhut_bar_lab")]
        .into_iter().filter(|w| cfg.on(w.1)).collect();
    if wanted.is_empty() {
        return Ok(());
    }
    zoom::out_home(b)?;
    b.wait(0.6)?;
    let Some(hut) = hut(b)? else {
        say!("[HELPER] Helper Hut position unknown: set HELPER_HUT_POS or add templates/helperhut/helperhut_building.png");
        return Ok(());
    };
    let mut bar = None;
    for (kind, _, card) in wanted {
        if bar.is_none() {
            bar = select(b, hut)?;
        }
        let Some(f) = &bar else { return Ok(()) };
        let Some((x, y)) = b.vision.find(f, card, 0.8, BAR) else {
            say!("[HELPER] {kind}: helper card not recognised");
            b.save_picture(f, "helper_bar");
            continue;
        };
        // "Available in: 12h 15m" over the card
        if b.vision.find(f, "helperhut_available_in", 0.8, (x - 90, y - 90, x + 90, y - 20)).is_some() {
            say!("[HELPER] {kind}: helper on cooldown (Available in ...), skipping");
            continue;
        }
        bar = None;
        b.tap((x, y))?;
        b.wait(1.5)?;
        let window = b.grab()?;
        if b.vision.find(&window, "upgrade_window_close", 0.8, CROSS).is_some() {
            assign(b, &window, kind)?;
        }
        close_cross(b, CROSS, 3)?;
        deselect(b, 0.4)?;
    }
    if bar.is_some() {
        deselect(b, 0.4)?;
    }
    Ok(())
}

/// The longest upgrade stands first in the list.
fn assign(b: &Bot, window: &Frame, kind: &str) -> Res<()> {
    let Some(&at) = buttons(window, ASSIGN).first() else {
        say!("[HELPER] {kind}: no Assign button (helper busy / on cooldown)");
        b.save_picture(window, "helper_window");
        return Ok(());
    };
    b.tap(at)?;
    b.wait(1.2)?;
    if let Some(&confirm) = buttons(&b.grab()?, CONFIRM).first() {
        b.tap(confirm)?;
        b.wait(1.0)?;
    }
    say!("[HELPER] {kind}: helper assigned");
    Ok(())
}
