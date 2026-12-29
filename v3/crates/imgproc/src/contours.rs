use crate::{Img, Rect};

pub type Contour = Vec<(i32, i32)>;

const STEP: [(i32, i32); 8] = [(1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1), (1, 1)];

/// Outlines of the white areas (border following after Suzuki and Abe), corner points only.
/// `outer_only` leaves out holes and whatever lies inside another outline. Order as in OpenCV: last found first.
pub fn find_contours(mask: &Img, outer_only: bool) -> Vec<Contour> {
    let (w, h) = (mask.w + 2, mask.h + 2);
    let mut p = vec![0i8; w * h];
    for y in 0..mask.h {
        for (x, &v) in mask.row(y).iter().enumerate() {
            p[(y + 1) * w + x + 1] = (v != 0) as i8;
        }
    }
    let off: Vec<isize> = STEP.iter().map(|&(x, y)| y as isize * w as isize + x as isize).collect();
    let mut found = vec![];
    for y in 1..h - 1 {
        let (mut prev, mut last) = (0i8, 0usize);
        for x in 1..w - 1 {
            let i = y * w + x;
            let v = p[i];
            if v == prev {
                continue;
            }
            let mut hole = false;
            let mut start = prev == 0 && v == 1;
            if !start && v == 0 && prev >= 1 {
                if prev > 1 {
                    last = x - 1;
                }
                hole = true;
                start = true;
            }
            if start && !(outer_only && (hole || p[y * w + last] > 0)) {
                let i0 = i - hole as usize;
                found.push(follow(&mut p, i0, ((x - hole as usize) as i32 - 1, y as i32 - 1), hole, &off));
            }
            prev = p[i];
            if prev & !1 != 0 {
                last = x;
            }
        }
    }
    found.reverse();
    found
}

fn follow(p: &mut [i8], i0: usize, start: (i32, i32), hole: bool, off: &[isize]) -> Contour {
    const SEEN: i8 = 2;
    const RIGHT: i8 = 2 | -128;
    let go = |i: usize, s: usize| (i as isize + off[s & 7]) as usize;
    let stop = if hole { 0 } else { 4 };
    let mut s = stop;
    let mut i1;
    loop {
        s = (s + 7) & 7;
        i1 = go(i0, s);
        if p[i1] != 0 || s == stop {
            break;
        }
    }
    if s == stop {
        p[i0] = RIGHT;
        return vec![start];
    }
    let (mut out, mut at, mut i3, mut before) = (vec![], start, i0, s ^ 4);
    loop {
        let end = s;
        let mut i4;
        loop {
            s += 1;
            i4 = go(i3, s);
            if p[i4] != 0 || s >= 15 {
                break;
            }
        }
        s &= 7;
        if (s as u32).wrapping_sub(1) < end as u32 {
            p[i3] = RIGHT;
        } else if p[i3] == 1 {
            p[i3] = SEEN;
        }
        if s != before {
            out.push(at);
            before = s;
        }
        at = (at.0 + STEP[s].0, at.1 + STEP[s].1);
        if i4 == i0 && i3 == i1 {
            return out;
        }
        i3 = i4;
        s = (s + 4) & 7;
    }
}

pub fn bounding_rect(c: &[(i32, i32)]) -> Rect {
    let x = c.iter().map(|p| p.0).min().unwrap_or(0);
    let y = c.iter().map(|p| p.1).min().unwrap_or(0);
    let r = c.iter().map(|p| p.0).max().unwrap_or(-1);
    let b = c.iter().map(|p| p.1).max().unwrap_or(-1);
    Rect { x, y, w: r - x + 1, h: b - y + 1 }
}

/// Bounding boxes of the outer outlines.
pub fn outer_boxes(mask: &Img) -> Vec<Rect> {
    find_contours(mask, true).iter().map(|c| bounding_rect(c)).collect()
}

pub fn contour_area(c: &[(i32, i32)]) -> f64 {
    let n = c.len();
    let twice: i64 = (0..n).map(|i| {
        let (a, b) = (c[i], c[(i + 1) % n]);
        a.0 as i64 * b.1 as i64 - b.0 as i64 * a.1 as i64
    }).sum();
    twice.abs() as f64 / 2.0
}

pub fn convex_hull(c: &[(i32, i32)]) -> Contour {
    let mut p = c.to_vec();
    p.sort();
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let turn = |a: (i32, i32), b: (i32, i32), c: (i32, i32)| {
        (b.0 - a.0) as i64 * (c.1 - a.1) as i64 - (b.1 - a.1) as i64 * (c.0 - a.0) as i64
    };
    let half = |points: &mut dyn Iterator<Item = (i32, i32)>| {
        let mut o: Contour = vec![];
        for q in points {
            while o.len() >= 2 && turn(o[o.len() - 2], o[o.len() - 1], q) <= 0 {
                o.pop();
            }
            o.push(q);
        }
        o.pop();
        o
    };
    let mut hull = half(&mut p.iter().copied());
    hull.extend(half(&mut p.iter().rev().copied()));
    hull
}

/// Inside the polygon or on its edge (cv2.pointPolygonTest(...) >= 0).
pub fn inside_polygon(poly: &[(i32, i32)], x: i32, y: i32) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let cross = (b.0 - a.0) as i64 * (y - a.1) as i64 - (b.1 - a.1) as i64 * (x - a.0) as i64;
        if cross == 0 && x >= a.0.min(b.0) && x <= a.0.max(b.0) && y >= a.1.min(b.1) && y <= a.1.max(b.1) {
            return true;
        }
        if (a.1 > y) != (b.1 > y) && (cross > 0) == (b.1 > a.1) {
            inside = !inside;
        }
    }
    inside
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blob {
    pub rect: Rect,
    pub area: i32,
    pub centre: (f64, f64),
}

/// Connected white areas in reading order, and the picture of their numbers (0 = background, 1 = first blob).
pub fn blobs(mask: &Img, eight: bool) -> (Vec<Blob>, Vec<u32>) {
    let (w, h) = (mask.w, mask.h);
    let mut label = vec![0u32; w * h];
    let (mut out, mut todo) = (vec![], vec![]);
    let near: &[(i32, i32)] = if eight { &STEP } else { &[(1, 0), (0, -1), (-1, 0), (0, 1)] };
    for i in 0..w * h {
        if mask.d[i] == 0 || label[i] != 0 {
            continue;
        }
        let n = out.len() as u32 + 1;
        label[i] = n;
        todo.push(i);
        let (mut x1, mut y1, mut x2, mut y2, mut area, mut sx, mut sy) = (i32::MAX, i32::MAX, 0, 0, 0, 0f64, 0f64);
        while let Some(i) = todo.pop() {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            (x1, y1, x2, y2) = (x1.min(x), y1.min(y), x2.max(x), y2.max(y));
            area += 1;
            sx += x as f64;
            sy += y as f64;
            for (dx, dy) in near {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if mask.d[j] != 0 && label[j] == 0 {
                    label[j] = n;
                    todo.push(j);
                }
            }
        }
        out.push(Blob { rect: Rect { x: x1, y: y1, w: x2 - x1 + 1, h: y2 - y1 + 1 }, area,
                        centre: (sx / area as f64, sy / area as f64) });
    }
    (out, label)
}
