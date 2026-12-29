//! Get home from an unknown screen without restarting the game: tap a harmless button, else a red X, else press Back.
//! Okay, Confirm, Use, Buy, Upgrade and anything with a price are never tapped, so this cannot spend.
use crate::heal::find_words;
use core3::{ocr, say, Bot, Frame, Pt, Res};
use imgproc::{bounding_rect, close, contour_area, find_contours, hsv, in_range, Rect};

const STEPS: usize = 5;
/// Safe to tap, most telling first. One word alone must be nearly exact ("Player" is not "Later"); two words are
/// hardly there by chance, and the game's letters need the slack.
const SAFE: [(&[&str], f64); 7] = [(&["return", "home"], 0.75), (&["try", "again"], 0.75), (&["continue"], 0.9), (&["reload"], 0.9),
    (&["close"], 0.9), (&["later"], 0.9), (&["cancel"], 0.9)];

/// A harmless button, found by reading the screen.
pub fn safe_button(f: &Frame) -> Option<(Pt, String)> {
    let words = ocr::words(f);
    SAFE.iter().find_map(|(phrase, alike)| {
        let a = find_words(&words, phrase, *alike)?;
        Some((((a.0 + a.2) / 2, (a.1 + a.3) / 2), phrase.join(" ")))
    })
}

/// The red X of a window in the upper half of the screen, the rightmost one.
pub fn close_cross(f: &Frame) -> Option<Pt> {
    let top = hsv(&f.crop((0, 0, f.w as i32, f.h as i32 / 2)));
    let red = in_range(&top, &[0, 150, 140], &[8, 255, 255]).or(&in_range(&top, &[172, 150, 140], &[180, 255, 255]));
    let white = in_range(&top, &[0, 0, 215], &[180, 60, 255]);
    let is_cross = |c: &Vec<Pt>| {
        let r: Rect = bounding_rect(c);
        let shape = r.w as f64 / r.h.max(1) as f64;
        // badges are smaller, banners wider; the X fills a part of the square
        let good = (38..=110).contains(&r.w) && (38..=110).contains(&r.h) && (0.72..=1.38).contains(&shape)
            && contour_area(c) / (r.w * r.h) as f64 >= 0.45 && (0.06..=0.5).contains(&white.crop_rect(r).fill_ratio());
        good.then_some(r)
    };
    let mut best: Option<Rect> = None;
    for r in find_contours(&close(&red, 9, 9), true).iter().filter_map(is_cross) {
        if best.is_none_or(|b| r.x > b.x) {
            best = Some(r);
        }
    }
    best.map(|r| (r.x + r.w / 2, r.y + r.h / 2))
}

/// True when the village is back and no restart is needed.
pub fn rescue(b: &Bot) -> Res<bool> {
    if !b.game_in_front() {
        return Ok(false); // closed or crashed: only a restart helps
    }
    for step in 1..=STEPS {
        let f = b.grab()?;
        if b.vision.is_home(&f) {
            if step > 1 {
                say!("[RESCUE] Back on the home village, no restart needed");
            }
            return Ok(step > 1); // home without a move: something else is wrong, let the restart happen
        }
        if let Some((at, name)) = safe_button(&f) {
            say!("[RESCUE] Step {step}: tapping \"{name}\"");
            b.tap(at)?;
        } else if let Some(at) = close_cross(&f) {
            say!("[RESCUE] Step {step}: tapping the close button at {at:?}");
            b.tap(at)?;
        } else {
            // closes most windows; over the bare village it asks "exit game?", which the next step answers with Cancel
            say!("[RESCUE] Step {step}: nothing safe to tap, pressing Back");
            b.back()?;
        }
        b.wait(2.5)?;
    }
    b.is_home()
}
