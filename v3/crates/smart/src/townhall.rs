//! A second opinion on the Town Hall's level at a place where one was found, from the artwork of the statistics page.
//! For the log only: it never decides about an attack.
use core3::{Frame, Pt};
use imgproc::{erode, resize, round_even, Img, Interp};
use std::path::Path;

const LEAST_SCORE: f32 = 0.62;
/// The best level must be this much better than the next one.
const LEAST_LEAD: f32 = 0.10;
const HEIGHTS: [usize; 7] = [75, 85, 95, 105, 115, 125, 135];
/// Further away it is a building next to the Town Hall.
const NEAR: i32 = 35;

/// A picture at one size: its solid pixels with place and colours.
struct Size {
    w: i32,
    h: i32,
    pixels: Vec<(i32, i32, [f32; 3])>,
}

pub struct Levels {
    pictures: Vec<(u32, Vec<Size>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// None when the pictures are not clear enough
    pub level: Option<u32>,
    pub best: u32,
    pub score: f32,
    pub lead: f32,
}

fn size(picture: &Img, height: usize) -> Option<Size> {
    let width = round_even(picture.w as f64 * height as f64 / picture.h as f64).max(1) as usize;
    let small = resize(picture, width, height, Interp::Area);
    let solid = erode(&small.channel(3).map(|v| if v > 200 { 255 } else { 0 }), 3, 3);
    let pixels: Vec<_> = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|&(x, y)| solid.at(x, y) > 0).map(|(x, y)| {
        let p = small.px(x, y);
        (x as i32, y as i32, [p[0] as f32, p[1] as f32, p[2] as f32])
    }).collect();
    (pixels.len() >= 100).then_some(Size { w: width as i32, h: height as i32, pixels })
}

impl Size {
    /// How well the picture fits with its corner at this place, -1 to 1, by every `step`th pixel.
    fn score(&self, img: &Img, (x, y): Pt, step: usize) -> f32 {
        let (mut n, mut cross, mut a, mut b, mut aa, mut bb) = (0f64, 0f64, [0f64; 3], [0f64; 3], 0f64, 0f64);
        for (px, py, t) in self.pixels.iter().step_by(step) {
            let p = img.px((x + px) as usize, (y + py) as usize);
            n += 1.0;
            for c in 0..3 {
                let (u, v) = (t[c] as f64, p[c] as f64);
                cross += u * v;
                a[c] += u;
                b[c] += v;
                aa += u * u;
                bb += v * v;
            }
        }
        for c in 0..3 {
            cross -= a[c] * b[c] / n;
            aa -= a[c] * a[c] / n;
            bb -= b[c] * b[c] / n;
        }
        let all = (aa.max(0.0) * bb.max(0.0)).sqrt();
        if all > 0.0 { (cross / all) as f32 } else { -1.0 }
    }

    /// The best fit with the picture's middle near (cx, cy): a rough look first, then closely around the best places.
    fn best(&self, img: &Img, (cx, cy): Pt) -> f32 {
        let (left, top) = (cx - self.w / 2, cy - self.h / 2);
        let fits = |dx: i32, dy: i32| dx * dx + dy * dy <= NEAR * NEAR && left + dx >= 0 && top + dy >= 0
            && left + dx + self.w <= img.w as i32 && top + dy + self.h <= img.h as i32;
        let mut rough: Vec<(f32, Pt)> = vec![];
        for dy in (-NEAR..=NEAR).step_by(3) {
            for dx in (-NEAR..=NEAR).step_by(3) {
                if fits(dx, dy) {
                    rough.push((self.score(img, (left + dx, top + dy), 5), (dx, dy)));
                }
            }
        }
        rough.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best = -1f32;
        for (_, (dx, dy)) in rough.into_iter().take(3) {
            for (x, y) in (-2..=2).flat_map(|y| (-2..=2).map(move |x| (dx + x, dy + y))).filter(|&(x, y)| fits(x, y)) {
                best = best.max(self.score(img, (left + x, top + y), 1));
            }
        }
        best
    }
}

impl Levels {
    /// `folder` holds th01.png to th19.png with a transparent background. None when there are none.
    pub fn load(folder: &Path) -> Option<Levels> {
        let pictures: Vec<_> = (1..=19).filter_map(|level| {
            let img = Img::decode_with_alpha(&std::fs::read(folder.join(format!("th{level:02}.png"))).ok()?).filter(|i| i.c == 4)?;
            Some((level, HEIGHTS.iter().filter_map(|h| size(&img, *h)).collect()))
        }).collect();
        (!pictures.is_empty()).then_some(Levels { pictures })
    }

    pub fn classify(&self, f: &Frame, (x, y): Pt) -> Option<Level> {
        let area = ((x - 100).max(0), (y - 105).max(0), (x + 100).min(f.w as i32), (y + 70).min(f.h as i32));
        let around = f.crop(area);
        if around.is_empty() || around.c != 3 || spread(&around) < 1.0 {
            return None;
        }
        let at = (x - area.0, y - area.1);
        let mut ranked: Vec<(u32, f32)> = self.pictures.iter().map(|(level, v)| (*level, v.iter().map(|p| p.best(&around, at)).fold(-1.0, f32::max))).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let ((best, score), second) = (*ranked.first()?, ranked.get(1)?.1);
        let lead = score - second;
        Some(Level { level: (score >= LEAST_SCORE && lead >= LEAST_LEAD).then_some(best), best, score, lead })
    }
}

fn spread(img: &Img) -> f64 {
    let mean = img.mean();
    (img.d.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / img.d.len() as f64).sqrt()
}
