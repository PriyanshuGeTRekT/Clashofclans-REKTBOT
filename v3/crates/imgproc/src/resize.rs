use crate::Img;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interp {
    Nearest,
    Linear,
    Cubic,
    Area,
}

const ONE: f32 = 2048.0;

/// Scale by a factor, as cv2.resize(img, None, fx=, fy=).
pub fn scale(img: &Img, fx: f64, fy: f64, how: Interp) -> Img {
    let w = (img.w as f64 * fx).round_ties_even().max(1.0) as usize;
    let h = (img.h as f64 * fy).round_ties_even().max(1.0) as usize;
    run(img, w, h, 1.0 / fx, 1.0 / fy, how)
}

pub fn resize(img: &Img, w: usize, h: usize, how: Interp) -> Img {
    let (fx, fy) = (w as f64 / img.w as f64, h as f64 / img.h as f64);
    run(img, w, h, 1.0 / fx, 1.0 / fy, how)
}

fn run(img: &Img, w: usize, h: usize, sx: f64, sy: f64, how: Interp) -> Img {
    if (w, h) == (img.w, img.h) {
        return img.clone();
    }
    let whole = |s: f64| (s - s.round()).abs() < f64::EPSILON;
    let fast = whole(sx) && whole(sy);
    match how {
        Interp::Nearest => nearest(img, w, h, sx, sy),
        Interp::Linear if fast && sx.round() == 2.0 && sy.round() == 2.0 => area_whole(img, w, h, 2, 2),
        Interp::Area if sx >= 1.0 && sy >= 1.0 => {
            if fast { area_whole(img, w, h, sx.round() as usize, sy.round() as usize) } else { area(img, w, h, sx, sy) }
        }
        Interp::Linear => weighted(img, w, h, &linear(w, sx, img.w), &linear(h, sy, img.h), 2),
        Interp::Area => weighted(img, w, h, &area_up(w, sx, img.w), &area_up(h, sy, img.h), 2),
        Interp::Cubic => weighted(img, w, h, &cubic(w, sx), &cubic(h, sy), 4),
    }
}

fn nearest(img: &Img, w: usize, h: usize, sx: f64, sy: f64) -> Img {
    let xs: Vec<usize> = (0..w).map(|x| ((x as f64 * sx).floor() as usize).min(img.w - 1)).collect();
    let mut d = Vec::with_capacity(w * h * img.c);
    for y in 0..h {
        let row = img.row(((y as f64 * sy).floor() as usize).min(img.h - 1));
        for &x in &xs {
            d.extend_from_slice(&row[x * img.c..(x + 1) * img.c]);
        }
    }
    Img { w, h, c: img.c, d }
}

/// First source pixel and the weights (times 2048) for every target pixel.
type Taps = Vec<(i32, [i32; 4])>;

fn fixed(v: f32) -> i32 {
    (v * ONE).round_ties_even() as i32
}

fn linear(n: usize, s: f64, src: usize) -> Taps {
    (0..n).map(|i| {
        let f = ((i as f64 + 0.5) * s - 0.5) as f32;
        let mut at = f.floor() as i32;
        let mut f = f - at as f32;
        if at < 0 {
            (at, f) = (0, 0.0);
        }
        if at >= src as i32 - 1 {
            (at, f) = (src as i32 - 1, 0.0);
        }
        (at, [fixed(1.0 - f), fixed(f), 0, 0])
    }).collect()
}

fn area_up(n: usize, s: f64, src: usize) -> Taps {
    let inv = 1.0 / s;
    (0..n).map(|i| {
        let mut at = (i as f64 * s).floor() as i32;
        let f = ((i + 1) as f64 - (at + 1) as f64 * inv) as f32;
        let mut f = if f <= 0.0 { 0.0 } else { f - f.floor() };
        if at >= src as i32 - 1 {
            (at, f) = (src as i32 - 1, 0.0);
        }
        (at, [fixed(1.0 - f), fixed(f), 0, 0])
    }).collect()
}

fn cubic(n: usize, s: f64) -> Taps {
    const A: f32 = -0.75;
    (0..n).map(|i| {
        let f = ((i as f64 + 0.5) * s - 0.5) as f32;
        let at = f.floor() as i32;
        let x = f - at as f32;
        let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
        let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
        let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
        (at - 1, [fixed(c0), fixed(c1), fixed(c2), fixed(1.0 - c0 - c1 - c2)])
    }).collect()
}

fn weighted(img: &Img, w: usize, h: usize, xs: &Taps, ys: &Taps, n: usize) -> Img {
    let c = img.c;
    let line = |y: usize| -> Vec<i32> {
        let row = img.row(y);
        let mut out = Vec::with_capacity(w * c);
        for (at, k) in xs {
            for ch in 0..c {
                let mut sum = 0;
                for (j, k) in k[..n].iter().enumerate() {
                    let x = (at + j as i32).clamp(0, img.w as i32 - 1) as usize;
                    sum += row[x * c + ch] as i32 * k;
                }
                out.push(sum);
            }
        }
        out
    };
    let mut lines: Vec<Option<Vec<i32>>> = vec![None; img.h];
    let mut d = Vec::with_capacity(w * h * c);
    for (at, k) in ys {
        let rows: Vec<usize> = (0..n as i32).map(|j| (at + j).clamp(0, img.h as i32 - 1) as usize).collect();
        for &r in &rows {
            if lines[r].is_none() {
                lines[r] = Some(line(r));
            }
        }
        for old in lines.iter_mut().take(rows[0]) {
            *old = None;
        }
        let r: Vec<&Vec<i32>> = rows.iter().map(|&r| lines[r].as_ref().unwrap()).collect();
        if n == 2 {
            for i in 0..w * c {
                let v = (((k[0] * (r[0][i] >> 4)) >> 16) + ((k[1] * (r[1][i] >> 4)) >> 16) + 2) >> 2;
                d.push(v.clamp(0, 255) as u8);
            }
        } else {
            for i in 0..w * c {
                let v = (0..4).map(|j| r[j][i] as i64 * k[j] as i64).sum::<i64>();
                d.push(((v + (1 << 21)) >> 22).clamp(0, 255) as u8);
            }
        }
    }
    Img { w, h, c, d }
}

fn area_whole(img: &Img, w: usize, h: usize, nx: usize, ny: usize) -> Img {
    let c = img.c;
    let mut d = Vec::with_capacity(w * h * c);
    let full = 1.0f32 / (nx * ny) as f32;
    for y in 0..h {
        for x in 0..w {
            for ch in 0..c {
                let (mut sum, mut count) = (0u32, 0u32);
                for yy in y * ny..((y + 1) * ny).min(img.h) {
                    for xx in x * nx..((x + 1) * nx).min(img.w) {
                        sum += img.d[(yy * img.w + xx) * c + ch] as u32;
                        count += 1;
                    }
                }
                let whole = count == (nx * ny) as u32;
                d.push(if whole && nx == 2 && ny == 2 { ((sum + 2) >> 2) as u8 }
                       else if whole { (sum as f32 * full).round_ties_even() as u8 }
                       else { (sum as f32 / count.max(1) as f32).round_ties_even() as u8 });
            }
        }
    }
    Img { w, h, c, d }
}

/// (target, source, weight) of a reduction by a factor that is not a whole number.
fn area_table(n: usize, s: f64, src: usize) -> Vec<Vec<(usize, f32)>> {
    (0..n).map(|i| {
        let a = i as f64 * s;
        let b = a + s;
        let cell = s.min(src as f64 - a);
        let first = a.ceil() as i64;
        let last = (b.floor() as i64).min(src as i64 - 1);
        let first = first.min(last);
        let mut t = vec![];
        if first as f64 - a > 1e-3 {
            t.push(((first - 1) as usize, ((first as f64 - a) / cell) as f32));
        }
        for x in first..last {
            t.push((x as usize, (1.0 / cell) as f32));
        }
        if b - last as f64 > 1e-3 {
            t.push((last as usize, ((b - last as f64).min(1.0).min(cell) / cell) as f32));
        }
        t
    }).collect()
}

fn area(img: &Img, w: usize, h: usize, sx: f64, sy: f64) -> Img {
    let c = img.c;
    let (xs, ys) = (area_table(w, sx, img.w), area_table(h, sy, img.h));
    let mut d = Vec::with_capacity(w * h * c);
    let mut buf = vec![0f32; w * c];
    for rows in &ys {
        let mut sum = vec![0f32; w * c];
        for &(y, beta) in rows {
            let row = img.row(y);
            buf.iter_mut().for_each(|v| *v = 0.0);
            for (x, cols) in xs.iter().enumerate() {
                for &(sx, alpha) in cols {
                    for ch in 0..c {
                        buf[x * c + ch] += row[sx * c + ch] as f32 * alpha;
                    }
                }
            }
            for (s, b) in sum.iter_mut().zip(&buf) {
                *s += b * beta;
            }
        }
        d.extend(sum.iter().map(|v| v.round_ties_even().clamp(0.0, 255.0) as u8));
    }
    Img { w, h, c, d }
}
