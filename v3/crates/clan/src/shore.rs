//! The shore of the home village, where the airship to the Clan Capital and the Forge are, and the flight there and back.
use crate::keep_picture;
use core3::{say, zoom, Area, Bot, Frame, Pt, Res};
use imgproc::{resize, scale, Field, Img, Interp};
use rayon::prelude::*;

/// The shore is not always on the screen: these drags are made in turn until it is. Which one helps depends on the
/// scenery. (x1, y1, x2, y2)
pub const DRAGS: [(i32, i32, i32, i32); 7] = [(400, 600, 1100, 300), (800, 650, 800, 250), (800, 650, 800, 250),
    (1100, 450, 400, 450), (1100, 450, 400, 450), (800, 250, 800, 650), (800, 250, 800, 650)];
/// Sceneries have their own airship and workshop; the dark ones are small and grey.
pub const AIRSHIP: [&str; 2] = ["capital_airship", "capital_airship_dark"];
pub const WORKSHOP: [&str; 2] = ["forge_building", "forge_building_dark"];
/// Places without one reach 0.57, the airship below the sign of a raid weekend 0.73.
const NEEDED: f32 = 0.66;
/// While raid attacks are left, a red sign with their number covers this part of the airship.
const SIGN: f64 = 0.32;
const SCALES: [f64; 12] = [1.0, 1.05, 1.1, 0.95, 0.9, 1.15, 1.2, 0.85, 0.8, 0.7, 0.6, 0.5];
/// Buttons of the village: the small grey airship looks like the "<" of the bottom bar.
const BUTTONS: [Area; 6] = [(0, 0, 400, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900),
    (340, 780, 820, 900), (1270, 380, 1600, 900)];

const TITLE: Area = (640, 25, 960, 100);
const HOME_BUTTON: Pt = (105, 800);
const NEXT_RAID: Area = (600, 740, 1000, 860);
const NEXT_RAID_CLOSE: Pt = (1354, 102);

fn on_button(p: Pt) -> bool {
    BUTTONS.iter().any(|a| (a.0..a.2).contains(&p.0) && (a.1..a.3).contains(&p.1))
}

/// Best place and score of these pictures over all sizes. The whole screen is searched at half the size, and only the
/// best places are compared exactly.
pub fn best(b: &Bot, f: &Frame, pictures: &[&str]) -> Option<(f32, Pt)> {
    let grey = f.grey();
    let half = Field::new(&resize(grey, grey.w / 2, grey.h / 2, Interp::Area));
    // each with the place of its middle, as a share of its height
    let mut whole: Vec<(Img, f64)> = pictures.iter().filter_map(|k| b.vision.get(k)).map(|t| (t.img.clone(), 0.5)).collect();
    if pictures == AIRSHIP {
        let below = |(i, _): &(Img, f64)| (i.crop((0, (i.h as f64 * SIGN) as i32, i.w as i32, i.h as i32)), (0.5 - SIGN) / (1.0 - SIGN));
        whole.extend(whole.iter().map(below).collect::<Vec<_>>());
    }
    let jobs: Vec<(Img, f64)> = whole.iter().flat_map(|(t, middle)| {
        SCALES.map(|s| (if s == 1.0 { t.clone() } else { scale(t, s, s, if s < 1.0 { Interp::Area } else { Interp::Linear }) }, *middle))
    }).collect();
    jobs.par_iter().filter_map(|(t, middle)| {
        let (w, h) = (t.w as i32, t.h as i32);
        let mut m = half.scores(&resize(t, t.w / 2, t.h / 2, Interp::Area));
        let mut found: Option<(f32, Pt)> = None;
        if m.d.is_empty() {
            return None;
        }
        for a in BUTTONS {
            m.blank(((a.0 - w / 2) / 2, (a.1 - h / 2) / 2), ((a.2 - w / 2) / 2 - 1, (a.3 - h / 2) / 2 - 1), -1.0);
        }
        for _ in 0..4 {
            let top = m.min_max();
            if top.max < 0.3 {
                break;
            }
            let (x, y) = (top.max_at.0 * 2, top.max_at.1 * 2);
            m.blank((top.max_at.0 - 5, top.max_at.1 - 5), (top.max_at.0 + 5, top.max_at.1 + 5), -1.0);
            let (x, y) = ((x - 4).max(0), (y - 4).max(0));
            let exact = Field::new(&grey.crop((x, y, x + w + 8, y + h + 8))).scores(t);
            for (dx, dy, score) in exact.places(found.map_or(0.0, |f| f.0)) {
                let at = (x + dx + w / 2, y + dy + (h as f64 * middle) as i32);
                if !on_button(at) && found.is_none_or(|f| score > f.0) {
                    found = Some((score, at));
                }
            }
        }
        found
    }).max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Look a few times: the map still glides for a moment after a drag.
pub fn find(b: &Bot, pictures: &[&str], looks: usize) -> Res<(Option<Pt>, f32)> {
    let mut top = 0f32;
    for look in 0..looks {
        if look > 0 {
            b.wait(0.8)?;
        }
        if let Some((score, at)) = best(b, &b.grab()?, pictures) {
            top = top.max(score);
            if score >= NEEDED {
                return Ok((Some(at), score));
            }
        }
    }
    Ok((None, top))
}

pub fn drag(b: &Bot, d: (i32, i32, i32, i32)) -> Res<()> {
    b.swipe((d.0, d.1, d.2, d.3, 500))?;
    b.wait(1.5)
}

/// Put the map back where the other parts of the bot expect it.
pub fn drag_back(b: &Bot, drags: &[(i32, i32, i32, i32)]) -> Res<()> {
    for d in drags.iter().rev() {
        b.swipe((d.2, d.3, d.0, d.1, 500))?;
        b.wait(1.0)?;
    }
    Ok(())
}

pub fn on_capital(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "capital_title", 0.8, TITLE).is_some()
}

pub fn on_raid_map(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "capital_attacking_raid", 0.8, TITLE).is_some()
}

/// The button of the window that covers the Clan Capital, its title too, after the clan has finished a raid.
pub fn next_raid(b: &Bot, f: &Frame) -> Option<Pt> {
    b.vision.find(f, "capital_next_raid", 0.8, NEXT_RAID)
}

/// Close that window when it is there.
pub fn close_next_raid(b: &Bot) -> Res<()> {
    if next_raid(b, &b.grab()?).is_some() {
        b.tap(NEXT_RAID_CLOSE)?;
        b.wait(1.5)?;
    }
    Ok(())
}

/// Wait until a screen is there.
pub fn wait_screen(b: &Bot, seconds: f64, is: impl Fn(&Bot, &Frame) -> bool) -> Res<bool> {
    Ok(b.wait_until(seconds, 1.0, |b, f| Ok(is(b, f).then_some(())))?.is_some())
}

/// From the home village to the Clan Capital, where the window about a finished raid can be open. False when that did not
/// work.
pub fn fly(b: &Bot) -> Res<bool> {
    zoom::out(b)?;
    b.wait(0.5)?;
    let mut top = 0f32;
    for d in std::iter::once(None).chain(DRAGS.map(Some)) {
        if let Some(d) = d {
            drag(b, d)?;
        }
        let (at, score) = find(b, &AIRSHIP, 3)?;
        top = top.max(score);
        let Some(at) = at else { continue };
        say!("[CAPITAL] Airship found at {at:?} (score {score:.2}), flying to the Clan Capital");
        b.tap(at)?;
        if wait_screen(b, 15.0, |b, f| on_capital(b, f) || next_raid(b, f).is_some())? {
            return Ok(true);
        }
        say!("[CAPITAL] The Clan Capital did not open");
        keep_picture(b, "capital_no_capital")?;
        return Ok(false);
    }
    say!("[CAPITAL] Airship not found (best score {top:.2})");
    keep_picture(b, "capital_no_airship")?;
    drag_back(b, &DRAGS)?;
    Ok(false)
}

/// From the raid map or the Clan Capital back to the village. False when the village did not show.
pub fn go_home(b: &Bot) -> Res<bool> {
    for _ in 0..3 {
        close_next_raid(b)?;
        let mut f = b.grab()?;
        if on_raid_map(b, &f) {
            // the Map button is where Return Home is on the next screen
            b.tap(HOME_BUTTON)?;
            wait_screen(b, 10.0, on_capital)?;
            f = b.grab()?;
        }
        if on_capital(b, &f) {
            b.tap(HOME_BUTTON)?;
            if wait_screen(b, 20.0, |b, f| b.vision.is_home(f))? {
                return Ok(true);
            }
        } else if b.vision.is_home(&f) {
            return Ok(true);
        }
        b.wait(1.0)?;
    }
    b.is_home()
}
