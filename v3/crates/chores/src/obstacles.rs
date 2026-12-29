//! Remove trees, bushes, trunks and stumps. Removing costs a little gold or elixir and needs no builder.
//! Things of events (Christmas trees, cakes) are left alone: players collect them.
//!
//! The pictures are cut out along the edge of the thing, so they fit on every scenery; the colours of a hit are checked
//! as well as its shape.
use crate::look::{best_sized, deselect, peaks, without, HUD};
use core3::{paths, say, zoom, Area, Bot, Frame, Pt, Res};
use imgproc::{resize, scale, Img, Interp, Map};
use rayon::prelude::*;
use std::sync::Arc;

const EVERY: f64 = 1800.0;
/// When a run could not take everything it saw.
const MORE_LEFT: f64 = 300.0;
const MAX_PER_RUN: usize = 10;
/// Taps per run, also on things that turn out to have no Remove button.
const MAX_TRIES: usize = 16;
/// Mean difference per colour value; other things with a similar shape differ by 31 and more.
const MAX_COLOUR_DIFF: f64 = 30.0;
const BAR: Area = (300, 600, 1300, 800);

/// Fine needles never line up exactly, so the pine scores low; smooth walls, clouds and menus come close to the large
/// plain pictures, so those have to fit better.
fn needed(name: &str) -> f32 {
    match name {
        "pine" => 0.45,
        "stump" | "stump2" => 0.83,
        "tree" | "snow_tree" => 0.9,
        "tree2" => 0.88,
        "snow_tree2" => 0.85,
        "snow_stump" | "snow_stump2" => 0.87,
        _ => 0.8,
    }
}

pub fn due(b: &Bot) -> bool {
    b.cfg().on("REMOVE_OBSTACLES") && b.due("obstacles")
}

/// A picture of which only a part counts, prepared for a quick search.
struct Shape {
    /// see-through parts have the mean colour, so they add nothing to the comparison
    img: Img,
    /// the pixels that count: place, and colour less the mean colour
    used: Vec<(usize, usize, [f32; 3])>,
    /// length of those differences
    norm: f64,
    /// the largest rectangle (x1, y1, x2, y2) in which every pixel counts
    solid: (usize, usize, usize, usize),
}

impl Shape {
    fn new(pic: &Img, mask: &Img) -> Shape {
        let places: Vec<(usize, usize)> = (0..pic.h).flat_map(|y| (0..pic.w).map(move |x| (x, y))).filter(|&(x, y)| mask.at(x, y) > 0).collect();
        let mean = [0, 1, 2].map(|c| places.iter().map(|&(x, y)| pic.px(x, y)[c] as f64).sum::<f64>() / places.len().max(1) as f64);
        let mut img = Img { d: mean.map(|v| v.round() as u8).repeat(pic.w * pic.h), ..*pic };
        for &(x, y) in &places {
            let i = (y * pic.w + x) * 3;
            img.d[i..i + 3].copy_from_slice(pic.px(x, y));
        }
        let used: Vec<_> = places.iter().map(|&(x, y)| (x, y, [0, 1, 2].map(|c| (pic.px(x, y)[c] as f64 - mean[c]) as f32))).collect();
        let norm = used.iter().flat_map(|u| u.2).map(|v| v as f64 * v as f64).sum::<f64>().sqrt();
        Shape { img, used, norm, solid: largest_rectangle(mask) }
    }

    /// Score with only the counting pixels, as TM_CCOEFF_NORMED with a mask; -1 on plain ground.
    fn score(&self, f: &Img, x: usize, y: usize) -> f32 {
        let (mut cross, mut sums, mut squares) = (0f64, [0u64; 3], 0u64);
        for (dx, dy, t) in &self.used {
            for (c, &p) in f.px(x + dx, y + dy).iter().enumerate() {
                cross += p as f64 * t[c] as f64;
                sums[c] += p as u64;
                squares += p as u64 * p as u64;
            }
        }
        let spread = squares as f64 - sums.iter().map(|&s| s as f64 * s as f64).sum::<f64>() / self.used.len().max(1) as f64;
        let score = cross / (spread.max(0.0).sqrt() * self.norm);
        if score.is_finite() && score <= 1.001 { score as f32 } else { -1.0 }
    }

    fn colour_diff(&self, f: &Img, x: usize, y: usize) -> f64 {
        let sum: u64 = self.used.iter().flat_map(|&(dx, dy, _)| f.px(x + dx, y + dy).iter().zip(self.img.px(dx, dy)))
            .map(|(a, b)| a.abs_diff(*b) as u64).sum();
        sum as f64 / (self.used.len() * 3).max(1) as f64
    }

    /// Exact scores, but only where they can reach the threshold; -1 elsewhere.
    ///
    /// The plain search of the whole rectangle gives the upper part of the fraction for every place at once. The lower
    /// part, how much the ground varies under the counting pixels, is at least what it is in the solid rectangle.
    fn scores(&self, f: &Frame, sums: &Sums, threshold: f32) -> Map {
        let mut m = f.scores(&self.img, f.whole());
        let (tw, th) = (self.img.w, self.img.h);
        let (x1, y1, x2, y2) = self.solid;
        let w = m.w.max(1);
        m.d.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                let upper = *v as f64 * sums.spread(x, y, x + tw, y + th).sqrt();
                let lower = sums.spread(x + x1, y + y1, x + x2, y + y2).sqrt();
                *v = if upper > 0.0 && upper >= (threshold as f64 - 0.03) * lower { self.score(f, x, y) } else { -1.0 };
            }
        });
        m
    }

    fn find(&self, f: &Frame, sums: &Sums, threshold: f32) -> Vec<(f32, Pt)> {
        let (hw, hh) = (self.img.w as i32 / 2, self.img.h as i32 / 2);
        peaks(&self.scores(f, sums, threshold), &self.img, threshold, (hw + 1, hh + 1)).into_iter().take(40)
            .filter(|(_, p)| self.colour_diff(f, (p.0 - hw) as usize, (p.1 - hh) as usize) <= MAX_COLOUR_DIFF).collect()
    }
}

fn largest_rectangle(mask: &Img) -> (usize, usize, usize, usize) {
    let mut best = (0, 0, 0, 0);
    for y1 in 0..mask.h {
        let mut whole = vec![true; mask.w];
        for y2 in y1..mask.h {
            let mut start = 0;
            for x in 0..mask.w {
                whole[x] &= mask.at(x, y2) > 0;
                if !whole[x] {
                    start = x + 1;
                } else if (x + 1 - start) * (y2 + 1 - y1) > (best.2 - best.0) * (best.3 - best.1) {
                    best = (start, y1, x + 1, y2 + 1);
                }
            }
        }
    }
    best
}

/// Sums over everything above and left: per colour, and of the squares. They may run over; differences stay right.
struct Sums {
    w: usize,
    d: Vec<[u32; 4]>,
}

impl Sums {
    fn new(f: &Img) -> Sums {
        let w = f.w + 1;
        let mut d = vec![[0u32; 4]; w * (f.h + 1)];
        for y in 0..f.h {
            let mut row = [0u32; 4];
            for x in 0..f.w {
                for (c, &p) in f.px(x, y).iter().enumerate() {
                    row[c] = row[c].wrapping_add(p as u32);
                    row[3] = row[3].wrapping_add(p as u32 * p as u32);
                }
                let up = d[y * w + x + 1];
                d[(y + 1) * w + x + 1] = [0, 1, 2, 3].map(|i| up[i].wrapping_add(row[i]));
            }
        }
        Sums { w, d }
    }

    /// Squared distance of the pixels in a rectangle from their mean colour.
    fn spread(&self, x1: usize, y1: usize, x2: usize, y2: usize) -> f64 {
        let at = |x: usize, y: usize| self.d[y * self.w + x];
        let (a, b, c, d) = (at(x1, y1), at(x2, y1), at(x1, y2), at(x2, y2));
        let s = [0, 1, 2, 3].map(|i| d[i].wrapping_add(a[i]).wrapping_sub(b[i]).wrapping_sub(c[i]) as f64);
        let n = ((x2 - x1) * (y2 - y1)).max(1) as f64;
        (s[3] - (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]) / n).max(0.0)
    }
}

/// Give see-through pixels the colour of their neighbours, ring by ring, so resizing mixes nothing foreign into the edge.
fn fill_outside(pic: &mut Img, mask: &Img) {
    let mut known: Vec<bool> = mask.d.iter().map(|&v| v > 0).collect();
    loop {
        let mut ring = vec![];
        for y in 0..pic.h {
            for x in 0..pic.w {
                if known[y * pic.w + x] {
                    continue;
                }
                let (mut sum, mut n) = ([0u32; 3], 0);
                for ny in y.saturating_sub(1)..(y + 2).min(pic.h) {
                    for nx in x.saturating_sub(1)..(x + 2).min(pic.w) {
                        if known[ny * pic.w + nx] {
                            pic.px(nx, ny).iter().enumerate().for_each(|(c, &v)| sum[c] += v as u32);
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    ring.push((y * pic.w + x, sum.map(|s| (s / n) as u8)));
                }
            }
        }
        if ring.is_empty() {
            return;
        }
        for (i, colour) in ring {
            pic.d[i * 3..i * 3 + 3].copy_from_slice(&colour);
            known[i] = true;
        }
    }
}

struct Kind {
    name: String,
    pic: Img,
    mask: Img,
    shape: Shape,
}

/// The pictures of obstacles, read once.
#[derive(Default, Clone)]
struct Kinds(Option<Arc<Vec<Kind>>>);

fn kinds(b: &Bot) -> Arc<Vec<Kind>> {
    b.kept(|k: &mut Kinds| k.0.get_or_insert_with(|| {
        let mut all: Vec<Kind> = std::fs::read_dir(paths::app("templates/obstacles")).into_iter().flatten().flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_prefix("obstacle_")?.strip_suffix(".png")?.to_string();
            let raw = Img::decode_with_alpha(&std::fs::read(e.path()).ok()?).filter(|_| name != "remove_button")?;
            let mask = if raw.c == 4 { raw.channel(3).map(|a| if a > 127 { 255 } else { 0 }) } else { Img::filled(raw.w, raw.h, 255) };
            let mut pic = Img { w: raw.w, h: raw.h, c: 3, d: raw.d.chunks_exact(raw.c).flat_map(|p| [p[0], p[1], p[2]]).collect() };
            fill_outside(&mut pic, &mask);
            Some(Kind { name, shape: Shape::new(&pic, &mask), pic, mask })
        }).collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        Arc::new(all)
    }).clone())
}

/// (kind, middle) of every obstacle in the village, the surest first.
pub fn find(b: &Bot, f: &Frame) -> Vec<(String, Pt)> {
    find_sized(b, f, zoom::world(b))
}

/// The same for a village that is drawn `size` times as large as usual.
pub fn find_sized(b: &Bot, f: &Frame, size: f64) -> Vec<(String, Pt)> {
    let village = without(f, &HUD);
    let sums = Sums::new(&village);
    let mut found: Vec<(f32, String, Pt)> = vec![];
    for k in kinds(b).iter() {
        let limit = needed(&k.name);
        let mut hits = k.shape.find(&village, &sums, limit);
        if hits.is_empty() && (size - 1.0).abs() > 0.08 {
            let pic = scale(&k.pic, size, size, if size < 1.0 { Interp::Area } else { Interp::Linear });
            hits = Shape::new(&pic, &resize(&k.mask, pic.w, pic.h, Interp::Nearest)).find(&village, &sums, limit);
        }
        found.extend(hits.into_iter().map(|(score, at)| (score, k.name.clone(), at)));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<(String, Pt)> = vec![];
    for (_, name, at) in found {
        if out.iter().all(|(_, o)| apart(at, *o) > 20) {
            out.push((name, at)); // one thing can fit two pictures
        }
    }
    out
}

fn apart(a: Pt, b: Pt) -> i32 {
    (a.0 - b.0).abs() + (a.1 - b.1).abs()
}

/// A word on the bar of what is selected. The game writes it a little smaller when there are many buttons.
pub fn word(b: &Bot, f: &Frame, key: &str, threshold: f32) -> Option<Pt> {
    let t = b.vision.get(key)?;
    best_sized(f, &t.img, BAR, &[0.9, 0.95, 1.0, 1.05, 1.1, 1.15], Interp::Cubic).filter(|h| h.0.score >= threshold).map(|h| h.0.centre())
}

/// Press Remove for what was just tapped. False when it is something else.
fn remove(b: &Bot, picture: bool) -> Res<bool> {
    let f = b.grab()?;
    // a building or a wall; with several walls selected there is a "Remove Wall" button too
    if word(b, &f, "info_upgrade_text", 0.8).is_some() || word(b, &f, "info_add_wall_text", 0.75).is_some() {
        return Ok(false);
    }
    let Some(button) = word(b, &f, "obstacle_remove_button", 0.75) else {
        if picture {
            say!("[OBSTACLE] Remove button not recognised");
            b.save_picture(&f, "obstacle_bar");
        }
        return Ok(false);
    };
    b.tap(button)?;
    b.wait(1.0)?;
    Ok(true)
}

/// Places of this account that had no Remove button: trees that belong to the scenery.
#[derive(Default)]
struct Barren(Vec<Pt>);

pub fn run(b: &Bot) -> Res<()> {
    b.later("obstacles", EVERY);
    if kinds(b).is_empty() {
        say!("[OBSTACLE] No obstacle templates in templates/obstacles yet");
        return Ok(());
    }
    // one look is enough: nothing in the village moves while this runs
    let mut found = find(b, &b.grab()?);
    if found.is_empty() {
        say!("[OBSTACLE] No trees, bushes, trunks or stumps found");
        return Ok(());
    }
    b.kept_own(|k: &mut Barren| found.sort_by_key(|f| k.0.iter().any(|p| apart(*p, f.1) <= 30)));
    let (mut removed, mut failed) = (0, 0);
    for (name, at) in found.iter().take(MAX_TRIES) {
        if removed >= MAX_PER_RUN {
            break;
        }
        b.tap(*at)?;
        b.wait(1.0)?;
        if remove(b, failed == 0)? {
            removed += 1;
            say!("[OBSTACLE] Removing {name}");
        } else {
            failed += 1;
            b.kept_own(|k: &mut Barren| {
                k.0.push(*at);
                let old = k.0.len().saturating_sub(60);
                k.0.drain(..old);
            });
        }
        deselect(b, 0.8)?;
    }
    let left = found.len() - removed - failed;
    if removed > 0 && left > 0 {
        b.later("obstacles", MORE_LEFT);
        say!("[OBSTACLE] {removed} obstacle(s) removed, {left} more next time");
    } else if removed > 0 {
        say!("[OBSTACLE] {removed} obstacle(s) removed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quick search must agree with the plain masked one wherever the threshold is reached.
    #[test]
    fn quick_scores_equal_the_masked_search() {
        let noise = |w: usize, h: usize, seed: u64| {
            let mut r = fastrand::Rng::with_seed(seed);
            Img { w, h, c: 3, d: (0..w * h * 3).map(|_| r.u8(40..200)).collect() }
        };
        let pic = noise(20, 24, 1);
        let mask = Img { w: 20, h: 24, c: 1, d: (0..480).map(|i| if (i % 20 + i / 20) % 24 > 4 { 255 } else { 0 }).collect() };
        let mut screen = noise(200, 150, 2);
        for (x, y) in [(30, 40), (120, 90)] {
            for i in 0..480 {
                if mask.d[i] > 0 {
                    let at = ((y + i / 20) * 200 + x + i % 20) * 3;
                    let faded = pic.px(i % 20, i / 20).iter().zip(&screen.d[at..at + 3]).map(|(a, b)| ((*a as u32 * 2 + *b as u32) / 3) as u8).collect::<Vec<_>>();
                    screen.d[at..at + 3].copy_from_slice(&faded);
                }
            }
        }
        let f = Frame::new(screen);
        let quick = Shape::new(&pic, &mask).scores(&f, &Sums::new(&f), 0.45);
        let plain = imgproc::match_masked(&f, &pic, &mask);
        assert_eq!((quick.w, quick.h), (plain.w, plain.h));
        assert!(quick.at(30, 40) > 0.8 && quick.at(120, 90) > 0.8);
        for (q, p) in quick.d.iter().zip(&plain.d) {
            assert!(if *p >= 0.45 || *q >= 0.0 { (q - p).abs() < 1e-3 } else { *q == -1.0 }, "{q} {p}");
        }
    }
}
