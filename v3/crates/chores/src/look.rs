//! Looking and tapping that several chores share.
use core3::{vision::best_in_turn, Area, Bot, Frame, Hit, Pt, Res};
use imgproc::{blobs, close, hsv, in_range, scale, Img, Interp, Map};
use std::ops::RangeInclusive;

/// Where the game draws its own buttons over the village.
pub const HUD: [Area; 6] = [(0, 0, 360, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900), (340, 780, 820, 900), (1270, 380, 1600, 900)];

/// The screen with these parts black, so nothing is found on them.
pub fn without(f: &Frame, parts: &[Area]) -> Frame {
    let mut img = f.img.clone();
    let (w, h) = (img.w as i32, img.h as i32);
    for a in parts {
        let (x1, x2) = (a.0.clamp(0, w) as usize * img.c, a.2.clamp(0, w) as usize * img.c);
        for y in a.1.clamp(0, h)..a.3.clamp(0, h) {
            let row = y as usize * img.w * img.c;
            img.d[row + x1..row + x2].fill(0);
        }
    }
    Frame::new(img)
}

/// Middles of the best places in a score map, best first, none closer than `apart` to a better one.
pub fn peaks(m: &Map, tpl: &Img, threshold: f32, apart: Pt) -> Vec<(f32, Pt)> {
    let mut all = m.places(threshold);
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut out: Vec<(i32, i32, f32)> = vec![];
    for p in all {
        if out.iter().all(|o| (o.0 - p.0).abs() >= apart.0 || (o.1 - p.1).abs() >= apart.1) {
            out.push(p);
        }
    }
    out.into_iter().map(|(x, y, s)| (s, (x + tpl.w as i32 / 2, y + tpl.h as i32 / 2))).collect()
}

/// Best place of a picture over several sizes, and the size.
pub fn best_sized(f: &Frame, tpl: &Img, area: Area, sizes: &[f64], how: Interp) -> Option<(Hit, f64)> {
    best_in_turn(sizes, |&s| f.best(&if s == 1.0 { tpl.clone() } else { scale(tpl, s, s, how) }, area).map(|h| (h, s)), |h| h.0.score)
}

/// Middles of the solid green buttons in an area, top to bottom. `lowest` is the least hue, saturation and brightness.
pub fn green_buttons(f: &Frame, area: Area, lowest: [i32; 3], w: RangeInclusive<i32>, h: RangeInclusive<i32>) -> Vec<Pt> {
    let green = in_range(&hsv(&f.crop(area)), &lowest, &[85, 255, 255]);
    // most looks end here: far too little green for even the smallest button
    if (green.d.iter().filter(|v| **v > 0).count() as i32) < w.start() * h.start() / 4 {
        return vec![];
    }
    let mask = close(&green, 9, 9);
    let mut out: Vec<Pt> = blobs(&mask, true).0.into_iter()
        .filter(|b| w.contains(&b.rect.w) && h.contains(&b.rect.h) && b.area as f64 >= 0.6 * (b.rect.w * b.rect.h) as f64)
        .map(|b| (area.0 + b.centre.0 as i32, area.1 + b.centre.1 as i32)).collect();
    out.sort_by_key(|p| p.1);
    out
}

/// Share of the pixels of an HSV picture that pass a test, 0 for an empty one.
pub fn share(hsv: &Img, test: impl Fn(&[u8]) -> bool) -> f64 {
    hsv.d.chunks_exact(3).filter(|p| test(p)).count() as f64 / (hsv.w * hsv.h).max(1) as f64
}

pub fn median(mut v: Vec<i32>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable();
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) as f64 / 2.0
}

/// Close a window by its red X in this area, at most `rounds` times. The last screen without one.
pub fn close_cross(b: &Bot, area: Area, rounds: usize) -> Res<Frame> {
    for _ in 0..rounds {
        let f = b.grab()?;
        let Some(at) = b.vision.find(&f, "upgrade_window_close", 0.8, area) else { return Ok(f) };
        b.tap(at)?;
        b.wait(0.8)?;
    }
    b.grab()
}

/// Tap empty ground, so nothing stays selected, and wait a moment.
pub fn deselect(b: &Bot, seconds: f64) -> Res<()> {
    b.tap_away()?;
    b.wait(seconds)
}
