//! The button that makes a battle run four times as fast: green with a 1, grey with a 4 once it is on. It is never tapped
//! again then, that would switch it off.
use crate::fight::Fight;
use core3::{say, Area, Img, Res};
use imgproc::{bounding_rect, contour_area, find_contours, gray, hsv, in_range, match_template, outer_boxes, resize, Interp};

const TILE: (usize, usize) = (97, 103);
const TRIES: u32 = 4;

fn tile(img: &Img, a: Area) -> Option<Img> {
    let c = img.crop(a);
    ((c.w as i32, c.h as i32) == (a.2 - a.0, a.3 - a.1) && !c.is_empty()).then(|| resize(&c, TILE.0, TILE.1, Interp::Linear))
}

/// The green button with the 1.
pub fn find_one(img: &Img, picture: &Img) -> Option<Area> {
    let (w, h) = (img.w as f64, img.h as f64);
    let (x0, y0) = ((w * 0.6) as i32, (h * 0.3) as i32);
    let green = in_range(&hsv(&img.crop((x0, y0, img.w as i32, (h * 0.83) as i32))), &[28, 70, 145], &[55, 255, 255]);
    let one = resize(picture, TILE.0, TILE.1, Interp::Linear);
    let one = if one.c == 3 { gray(&one) } else { one }.crop((20, 25, 77, 73));
    let mut best = (0.78, None);
    for c in find_contours(&green, false) {
        let r = bounding_rect(&c);
        let (rw, rh) = (r.w as f64, r.h as f64);
        if !(0.04 * w..=0.087 * w).contains(&rw) || !(0.85..=1.15).contains(&(rh / rw)) || contour_area(&c) < 0.72 * rh * rw {
            continue;
        }
        let y = y0 + r.y - (rh * 0.02).round_ties_even() as i32;
        let a = (x0 + r.x, y, x0 + r.x + r.w, y + (rh * 1.06).round_ties_even() as i32);
        let Some(t) = tile(img, a) else { continue };
        let score = match_template(&gray(&t).crop((16, 21, 81, 77)), &one).min_max().max;
        if score > best.0 {
            best = (score, Some(a));
        }
    }
    best.1
}

/// Two wide white signs on grey: the 4 and the x. A 1 is much narrower.
pub fn shows_four(img: &Img, at: Area) -> bool {
    let Some(t) = tile(img, at).map(|t| hsv(&t)) else { return false };
    let grey = t.d.chunks_exact(3).filter(|p| p[1] < 36 && p[2] >= 105).count();
    if (grey as f64) < 0.65 * (TILE.0 * TILE.1) as f64 {
        return false;
    }
    let boxes = outer_boxes(&in_range(&t, &[0, 0, 228], &[180, 44, 255]));
    let sign = |x: std::ops::RangeInclusive<i32>, y: std::ops::RangeInclusive<i32>, w: std::ops::RangeInclusive<i32>, h: std::ops::RangeInclusive<i32>| {
        boxes.iter().any(|b| x.contains(&b.x) && y.contains(&b.y) && w.contains(&b.w) && h.contains(&b.h))
    };
    sign(16..=26, 26..=37, 21..=32, 22..=35) && sign(45..=55, 32..=42, 20..=30, 19..=31)
}

#[derive(Default)]
pub struct Speed {
    at: Option<Area>,
    done: bool,
    next: f64,
    tries: u32,
}

impl Speed {
    pub fn check(&mut self, f: &mut Fight) -> Res<()> {
        if self.done || f.b.now() < self.next {
            return Ok(());
        }
        let shot = f.see()?;
        if self.at.is_some_and(|a| shows_four(&shot, a)) {
            self.done = true;
            say!("[BATTLE] 4x confirmed");
            return Ok(());
        }
        let Some(picture) = f.b.vision.get("fastforward").filter(|_| self.tries < TRIES) else { return Ok(()) };
        let Some(a) = find_one(&shot, &picture.img) else { return Ok(()) };
        if !f.ready()? {
            return Ok(());
        }
        self.at = Some(a);
        f.tap((a.0 + (a.2 - a.0) / 2, a.1 + (a.3 - a.1) / 2))?;
        self.tries += 1;
        self.next = f.b.now() + 1.0;
        say!("[BATTLE] 1x visible, requested 4x (attempt {})", self.tries);
        Ok(())
    }
}
