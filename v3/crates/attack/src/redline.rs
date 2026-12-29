//! The deploy border of an enemy village ("red line"). While scouting, the game draws it as a thin dashed line, redder
//! and darker than the ground. Rays go from the outer edges into the village and stop at that line, or one tile before
//! the first building when a ray slipped through a gap. A decoration can stop a ray early: that only moves the place
//! outwards, where troops can go in as well.
use crate::geometry::{between, dist, middle, Side, DIAMOND_MIDDLE, EDGES, P};
use core3::{Area, Img};
use imgproc::{blobs, close, dilate, fill_polygon, hsv, lab, median};
use rayon::prelude::*;

const RAYS: usize = 48;
/// one tile measured across
const TILE: f64 = 17.0;
/// rows below this are the cards
const ROWS: i32 = 750;
/// drawn over the map
const COVERED: [Area; 6] = [
    (0, 0, 380, 250), (680, 0, 920, 95), (1230, 0, 1600, 210), (0, 630, 230, 720), (1320, 570, 1600, 720), (0, 725, 1600, 900),
];
/// The ground is another colour in every scenery, so it is taken from a band just inside the edges, mostly open ground.
const BAND: (f64, f64) = (10.0, 60.0);
/// how far a ground pixel may be off in L, a, b: at least and, in a band full of decorations, at most
const TOLERANCE: [(f64, f64); 3] = [(28.0, 42.0), (10.0, 15.0), (12.0, 18.0)];
/// this much that is not ground in a row is a building or a wall
const BUILDING: f64 = 24.0;
/// the line only counts after this much open ground: before it is the rim of the map
const OPEN_GROUND: f64 = 24.0;
const STEP: f64 = 3.0;
const DEEPEST: f64 = 0.7;
/// stay this far outside the line
const MARGIN: f64 = 10.0;
/// pieces of line shorter than this are only texture
const SHORTEST: i32 = 60;

/// How far (px) the line lies inside each of the outer edges, at evenly spread places along it.
#[derive(Clone, Debug, PartialEq)]
pub struct RedLine(pub [Vec<f64>; 4]);

/// The direction from an edge into the village, and how far the middle is.
fn inward(s: Side) -> (P, f64) {
    let len = dist(s.0, s.1).max(1.0);
    let n = (-(s.1.1 - s.0.1) / len, (s.1.0 - s.0.0) / len);
    let m = middle(s);
    let d = (DIAMOND_MIDDLE.0 - m.0) * n.0 + (DIAMOND_MIDDLE.1 - m.1) * n.1;
    if d < 0.0 { ((-n.0, -n.1), -d) } else { (n, d) }
}

fn cover(mask: &mut Img) {
    for a in COVERED {
        for y in a.1..a.3.min(mask.h as i32) {
            let i = y as usize * mask.w;
            mask.d[i + a.0 as usize..i + a.2 as usize].fill(0);
        }
    }
}

/// The value in the middle of a list given as how often each of 0..256 occurs; `off` turns a value into what is sorted.
fn median_of(counts: &[u64; 256], off: impl Fn(usize) -> f64) -> f64 {
    let mut v: Vec<(f64, u64)> = counts.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| (off(i), *n)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: u64 = v.iter().map(|x| x.1).sum();
    let at = |k: u64| {
        let mut seen = 0;
        v.iter().find(|x| { seen += x.1; seen > k }).map_or(0.0, |x| x.0)
    };
    if total == 0 { 0.0 } else { (at((total - 1) / 2) + at(total / 2)) / 2.0 }
}

/// Open ground is white.
fn ground(lab: &Img) -> Img {
    let mut band = Img::new(lab.w, lab.h, 1);
    for s in EDGES {
        let (n, _) = inward(s);
        let p = |a: P, d: f64| ((a.0 + n.0 * d) as i32, (a.1 + n.1 * d) as i32);
        fill_polygon(&mut band, &[p(s.0, BAND.0), p(s.1, BAND.0), p(s.1, BAND.1), p(s.0, BAND.1)], 255);
    }
    cover(&mut band);
    let mut counts = [[0u64; 256]; 3];
    for (p, _) in lab.d.chunks_exact(3).zip(&band.d).filter(|(_, m)| **m > 0) {
        for c in 0..3 {
            counts[c][p[c] as usize] += 1;
        }
    }
    let range: [(i32, i32); 3] = std::array::from_fn(|c| {
        let mid = median_of(&counts[c], |v| v as f64);
        let spread = median_of(&counts[c], |v| (v as f64 - mid).abs());
        let t = (2.5 * spread).max(TOLERANCE[c].0).min(TOLERANCE[c].1) as i32;
        (mid as i32 - t, mid as i32 + t)
    });
    let d = lab.d.par_chunks_exact(3).with_min_len(20_000)
        .map(|p| if (0..3).all(|c| (range[c].0..=range[c].1).contains(&(p[c] as i32))) { 255 } else { 0 }).collect();
    // speckles of the ground's texture are closed first
    let mut m = close(&Img { w: lab.w, h: lab.h, c: 1, d }, 5, 5);
    cover(&mut m);
    m
}

/// Pixels of the dashed line.
fn line(img: &Img, lab: &Img) -> Img {
    let (l, a) = (lab.channel(0), lab.channel(1));
    let (l9, a9) = rayon::join(|| median(&l, 9), || median(&a, 9));
    let hsv = hsv(img);
    let mut mask = Img::new(img.w, img.h, 1);
    mask.d.par_iter_mut().with_min_len(20_000).enumerate().for_each(|(i, m)| {
        let redder = a.d[i] as i32 - a9.d[i] as i32 > 6 && (l.d[i] as i32 - l9.d[i] as i32) < -4;
        // dark sceneries draw it as a strong red
        let p = &hsv.d[i * 3..i * 3 + 3];
        let red = (p[0] <= 8 || p[0] >= 172) && p[1] >= 110 && (70..=230).contains(&p[2]);
        *m = if redder || red { 255 } else { 0 };
    });
    cover(&mut mask);
    // the line follows the tiles: keep only what lies on dashes in one of their two directions
    let thick = dilate(&mask, 3, 3);
    let (w, h) = (mask.w as i32, mask.h as i32);
    let inside = |v: i32, n: i32| if v < 0 { -v } else if v >= n { 2 * n - 2 - v } else { v };
    let on_dash = |x: i32, y: i32| [1, -1].iter().any(|slope| {
        let hits = (-12..=12).filter(|&i: &i32| {
            let dy = (i as f64 * 0.75 - 0.5).ceil() as i32 * slope;
            thick.at(inside(x + i, w) as usize, inside(y + dy, h) as usize) > 0
        }).count();
        hits >= 10
    });
    let keep: Vec<u8> = (0..mask.d.len()).into_par_iter().with_min_len(5_000)
        .map(|i| if mask.d[i] > 0 && on_dash(i as i32 % w, i as i32 / w) { 255 } else { 0 }).collect();
    let mut m = dilate(&Img { w: mask.w, h: mask.h, c: 1, d: keep }, 3, 3);
    let (parts, number) = blobs(&m, true);
    for (v, n) in m.d.iter_mut().zip(&number) {
        if *n > 0 && parts[*n as usize - 1].rect.w.max(parts[*n as usize - 1].rect.h) < SHORTEST {
            *v = 0;
        }
    }
    m
}

/// How deep one ray gets.
fn ray(ground: &Img, line: &Img, from: P, n: P, deepest: f64) -> f64 {
    let (mut depth, mut open, mut entered, mut solid) = (0.0, 0.0, false, None);
    let mut d = 0.0;
    while d <= deepest {
        let (x, y) = ((from.0 + n.0 * d).round_ties_even(), (from.1 + n.1 * d).round_ties_even());
        if x < 0.0 || y < 0.0 || x >= ground.w as f64 || y >= ground.h as f64 {
            break;
        }
        let (x, y) = (x as usize, y as usize);
        let free = ground.at(x, y) > 0;
        if free {
            open += STEP;
            solid = None;
            entered |= open >= OPEN_GROUND;
            if entered {
                depth = d;
            }
        } else {
            open = 0.0;
        }
        if line.at(x, y) > 0 && d >= OPEN_GROUND {
            return d - MARGIN;
        }
        if !free && entered {
            let start = *solid.get_or_insert(d);
            if d - start >= BUILDING {
                return start - TILE;
            }
        }
        d += STEP;
    }
    depth
}

/// Single rays slip between buildings or stop at a decoration: the lower quarter of the neighbours, then a short average.
fn smooth(v: &[f64]) -> Vec<f64> {
    let low: Vec<f64> = (0..v.len()).map(|i| {
        let mut near = v[i.saturating_sub(4)..(i + 5).min(v.len())].to_vec();
        near.sort_by(f64::total_cmp);
        let at = 0.25 * (near.len() - 1) as f64;
        let k = at as usize;
        near[k] + (near[(k + 1).min(near.len() - 1)] - near[k]) * (at - k as f64)
    }).collect();
    (0..low.len()).map(|i| (low[i.saturating_sub(1)] + low[i] + low[(i + 1).min(low.len() - 1)]) / 3.0).collect()
}

/// Find the line on a scouting screen (1600x900).
pub fn detect(f: &Img) -> Option<RedLine> {
    if (f.w, f.h, f.c) != (1600, 900, 3) {
        return None;
    }
    let img = f.crop((0, 0, 1600, ROWS));
    let lab = lab(&img);
    let (ground, line) = rayon::join(|| ground(&lab), || line(&img, &lab));
    Some(RedLine(EDGES.map(|s| {
        let (n, far) = inward(s);
        let rays: Vec<f64> = (0..RAYS).map(|i| {
            ray(&ground, &line, between(s.0, s.1, (i as f64 + 0.5) / RAYS as f64), n, far * DEEPEST).max(0.0)
        }).collect();
        smooth(&rays)
    })))
}

impl RedLine {
    /// How deep the line lies at `t` (0 to 1) of an edge.
    pub fn depth(&self, edge: usize, t: f64) -> f64 {
        let d = &self.0[edge];
        let at = (t * d.len() as f64 - 0.5).clamp(0.0, d.len() as f64 - 1.0);
        let i = at as usize;
        d[i] + (d[(i + 1).min(d.len() - 1)] - d[i]) * (at - i as f64)
    }

    pub fn average(&self) -> f64 {
        let all: Vec<f64> = self.0.iter().flatten().copied().collect();
        all.iter().sum::<f64>() / all.len().max(1) as f64
    }

    /// The place on the line at `t` of an edge.
    pub fn at(&self, edge: usize, t: f64) -> P {
        self.move_in(edge, between(EDGES[edge].0, EDGES[edge].1, t))
    }

    /// A place on (or beyond the end of) an outer edge, moved in onto the line.
    pub fn move_in(&self, edge: usize, p: P) -> P {
        let (a, b) = EDGES[edge];
        let (n, _) = inward((a, b));
        let len = dist(a, b).max(1.0);
        let t = ((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / (len * len);
        let d = self.depth(edge, t.clamp(0.0, 1.0));
        (p.0 + n.0 * d, p.1 + n.1 * d)
    }
}
