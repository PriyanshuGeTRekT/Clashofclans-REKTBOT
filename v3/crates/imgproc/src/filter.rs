use crate::{Img, Map};
use rustfft::{num_complex::Complex, FftPlanner};

fn slide(img: &Img, kw: usize, kh: usize, pick: fn(u8, u8) -> u8) -> Img {
    let (w, h) = (img.w as i32, img.h as i32);
    let mut a = img.clone();
    let mut run = |along_x: bool, k: i32| {
        if k <= 1 {
            return;
        }
        let src = a.clone();
        for y in 0..h {
            for x in 0..w {
                let (at, n) = if along_x { (x, w) } else { (y, h) };
                let (lo, hi) = ((at - k / 2).max(0), (at - k / 2 + k - 1).min(n - 1));
                let get = |p: i32| src.d[if along_x { y * w + p } else { p * w + x } as usize];
                let mut v = get(lo);
                for p in lo + 1..=hi {
                    v = pick(v, get(p));
                }
                a.d[(y * w + x) as usize] = v;
            }
        }
    };
    run(true, kw as i32);
    run(false, kh as i32);
    a
}

pub fn dilate(img: &Img, kw: usize, kh: usize) -> Img {
    slide(img, kw, kh, u8::max)
}

pub fn erode(img: &Img, kw: usize, kh: usize) -> Img {
    slide(img, kw, kh, u8::min)
}

/// Fill gaps smaller than the kernel (MORPH_CLOSE).
pub fn close(img: &Img, kw: usize, kh: usize) -> Img {
    erode(&dilate(img, kw, kh), kw, kh)
}

/// Remove specks smaller than the kernel (MORPH_OPEN).
pub fn open(img: &Img, kw: usize, kh: usize) -> Img {
    dilate(&erode(img, kw, kh), kw, kh)
}

pub fn median(img: &Img, k: usize) -> Img {
    let (w, h, r) = (img.w as i32, img.h as i32, (k / 2) as i32);
    let half = (k * k / 2) as u32;
    let mut out = img.clone();
    let get = |x: i32, y: i32| img.d[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize] as usize;
    for y in 0..h {
        let mut hist = [0u32; 256];
        for yy in y - r..=y + r {
            for xx in -r..=r {
                hist[get(xx, yy)] += 1;
            }
        }
        for x in 0..w {
            if x > 0 {
                for yy in y - r..=y + r {
                    hist[get(x - r - 1, yy)] -= 1;
                    hist[get(x + r, yy)] += 1;
                }
            }
            let mut sum = 0;
            let v = hist.iter().position(|n| {
                sum += n;
                sum > half
            }).unwrap_or(0);
            out.d[(y * w + x) as usize] = v as u8;
        }
    }
    out
}

fn mirror(i: i32, n: i32) -> usize {
    if n == 1 {
        return 0;
    }
    let mut i = i;
    while i < 0 || i >= n {
        i = if i < 0 { -i } else { 2 * n - 2 - i };
    }
    i as usize
}

/// cv2.filter2D with a small kernel (row by row), edges mirrored.
pub fn filter(img: &Map, kernel: &[f32], kw: usize, kh: usize) -> Map {
    let taps: Vec<(i32, i32, f32)> = kernel.iter().enumerate().filter(|(_, &v)| v != 0.0)
        .map(|(i, &v)| ((i % kw) as i32 - (kw / 2) as i32, (i / kw) as i32 - (kh / 2) as i32, v)).collect();
    let mut out = Map::new(img.w, img.h);
    let (w, h) = (img.w as i32, img.h as i32);
    for y in 0..h {
        for x in 0..w {
            out.d[(y * w + x) as usize] = taps.iter()
                .map(|(dx, dy, k)| img.d[mirror(y + dy, h) * w as usize + mirror(x + dx, w)] * k).sum();
        }
    }
    out
}

/// Mean of the kw x kh surroundings, edges mirrored.
pub fn box_mean(img: &Map, kw: usize, kh: usize) -> Map {
    let (w, h) = (img.w as i32, img.h as i32);
    let mut mid = vec![0f64; img.d.len()];
    for y in 0..h as usize {
        let row = &img.d[y * w as usize..];
        let get = |x: i32| row[mirror(x, w)] as f64;
        let r = (kw / 2) as i32;
        let mut sum: f64 = (-r..-r + kw as i32).map(get).sum();
        for x in 0..w {
            mid[y * w as usize + x as usize] = sum;
            sum += get(x - r + kw as i32) - get(x - r);
        }
    }
    let mut out = Map::new(img.w, img.h);
    let r = (kh / 2) as i32;
    for x in 0..w as usize {
        let get = |y: i32| mid[mirror(y, h) * w as usize + x];
        let mut sum: f64 = (-r..-r + kh as i32).map(get).sum();
        for y in 0..h {
            out.d[y as usize * w as usize + x] = (sum / (kw * kh) as f64) as f32;
            sum += get(y - r + kh as i32) - get(y - r);
        }
    }
    out
}

pub fn canny(img: &Img, low: i32, high: i32) -> Img {
    let (w, h) = (img.w as i32, img.h as i32);
    let g = |x: i32, y: i32| img.d[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize] as i32;
    let n = img.d.len();
    let (mut gx, mut gy, mut mag) = (vec![0i32; n], vec![0i32; n], vec![0i32; n]);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            gx[i] = g(x + 1, y - 1) + 2 * g(x + 1, y) + g(x + 1, y + 1) - g(x - 1, y - 1) - 2 * g(x - 1, y) - g(x - 1, y + 1);
            gy[i] = g(x - 1, y + 1) + 2 * g(x, y + 1) + g(x + 1, y + 1) - g(x - 1, y - 1) - 2 * g(x, y - 1) - g(x + 1, y - 1);
            mag[i] = gx[i].abs() + gy[i].abs();
        }
    }
    let m = |x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { 0 } else { mag[(y * w + x) as usize] };
    let (mut kind, mut todo) = (vec![0u8; n], vec![]);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let v = mag[i];
            if v <= low {
                continue;
            }
            let (ax, ay) = (gx[i].abs() as i64, (gy[i].abs() as i64) << 15);
            let t22 = ax * 13573;
            let peak = if ay < t22 {
                v > m(x - 1, y) && v >= m(x + 1, y)
            } else if ay > t22 + (ax << 16) {
                v > m(x, y - 1) && v >= m(x, y + 1)
            } else {
                let s = if (gx[i] ^ gy[i]) < 0 { -1 } else { 1 };
                v > m(x - s, y - 1) && v > m(x + s, y + 1)
            };
            if peak {
                kind[i] = 1;
                if v > high {
                    kind[i] = 2;
                    todo.push((x, y));
                }
            }
        }
    }
    while let Some((x, y)) = todo.pop() {
        for yy in (y - 1).max(0)..=(y + 1).min(h - 1) {
            for xx in (x - 1).max(0)..=(x + 1).min(w - 1) {
                let k = &mut kind[(yy * w + xx) as usize];
                if *k == 1 {
                    *k = 2;
                    todo.push((xx, yy));
                }
            }
        }
    }
    Img { w: img.w, h: img.h, c: 1, d: kind.iter().map(|&k| if k == 2 { 255 } else { 0 }).collect() }
}

/// Fill a polygon, its edge included.
pub fn fill_polygon(img: &mut Img, poly: &[(i32, i32)], v: u8) {
    let n = poly.len();
    let (w, h) = (img.w as i32, img.h as i32);
    for y in 0..h {
        let mut xs = vec![];
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (a, b) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            if a.1 <= y && y < b.1 {
                xs.push(a.0 as f64 + (y - a.1) as f64 * (b.0 - a.0) as f64 / (b.1 - a.1) as f64);
            }
        }
        xs.sort_by(f64::total_cmp);
        for p in xs.chunks_exact(2) {
            for x in (p[0].round() as i32).max(0)..=(p[1].round() as i32).min(w - 1) {
                img.d[(y * w + x) as usize] = v;
            }
        }
    }
    for i in 0..n {
        line(img, poly[i], poly[(i + 1) % n], v);
    }
}

pub fn line(img: &mut Img, a: (i32, i32), b: (i32, i32), v: u8) {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    for i in 0..=n {
        let at = |p: i32, q: i32| (p as f64 + (q - p) as f64 * i as f64 / n as f64).round() as i32;
        let (x, y) = (at(a.0, b.0), at(a.1, b.1));
        if x >= 0 && y >= 0 && x < img.w as i32 && y < img.h as i32 {
            img.d[y as usize * img.w + x as usize] = v;
        }
    }
}

pub fn fill_ellipse(map: &mut Map, centre: (i32, i32), rx: i32, ry: i32, v: f32) {
    for y in (centre.1 - ry).max(0)..=(centre.1 + ry).min(map.h as i32 - 1) {
        for x in (centre.0 - rx).max(0)..=(centre.0 + rx).min(map.w as i32 - 1) {
            let (dx, dy) = ((x - centre.0) as f64 / (rx as f64 + 0.5), (y - centre.1) as f64 / (ry as f64 + 0.5));
            if dx * dx + dy * dy <= 1.0 {
                map.d[y as usize * map.w + x as usize] = v;
            }
        }
    }
}

/// How far the second picture has moved, and how sure that is (0 to 1): cv2.phaseCorrelate with a Hanning window.
pub fn phase_shift(a: &Img, b: &Img) -> ((f64, f64), f64) {
    let (w, h) = (crate::matching::fast_len(a.w), crate::matching::fast_len(a.h));
    let wave = |i: usize, n: usize| 0.5 * (1.0 - (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos());
    let mut plan = FftPlanner::<f64>::new();
    let mut spectrum = |img: &Img| {
        let mut d = vec![Complex::new(0.0, 0.0); w * h];
        for y in 0..img.h {
            for x in 0..img.w {
                d[y * w + x].re = img.d[y * img.w + x] as f64 * (wave(x, img.w) * wave(y, img.h)).sqrt();
            }
        }
        fft2(&mut plan, &mut d, w, h, false);
        d
    };
    let (fa, fb) = (spectrum(a), spectrum(b));
    let mut c: Vec<Complex<f64>> = fa.iter().zip(&fb).map(|(a, b)| {
        let p = a * b.conj();
        let m = p.norm();
        if m > f64::EPSILON { p / m } else { Complex::new(0.0, 0.0) }
    }).collect();
    fft2(&mut plan, &mut c, w, h, true);
    let at = |x: i64, y: i64| c[((y + h as i64 / 2 + h as i64 % 2) as usize % h) * w + (x + w as i64 / 2 + w as i64 % 2) as usize % w].re;
    let (mut best, mut peak) = (f64::NEG_INFINITY, (0i64, 0i64));
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if at(x, y) > best {
                best = at(x, y);
                peak = (x, y);
            }
        }
    }
    let (mut sum, mut sx, mut sy) = (0.0, 0.0, 0.0);
    for y in (peak.1 - 2).max(0)..=(peak.1 + 2).min(h as i64 - 1) {
        for x in (peak.0 - 2).max(0)..=(peak.0 + 2).min(w as i64 - 1) {
            let v = at(x, y);
            sum += v;
            sx += x as f64 * v;
            sy += y as f64 * v;
        }
    }
    ((w as f64 / 2.0 - sx / sum, h as f64 / 2.0 - sy / sum), sum / (w * h) as f64)
}

fn fft2(plan: &mut FftPlanner<f64>, d: &mut [Complex<f64>], w: usize, h: usize, back: bool) {
    let mut get = |n| if back { plan.plan_fft_inverse(n) } else { plan.plan_fft_forward(n) };
    let (fx, fy) = (get(w), get(h));
    d.chunks_exact_mut(w).for_each(|r| fx.process(r));
    let mut col = vec![Complex::new(0.0, 0.0); h];
    for x in 0..w {
        for y in 0..h {
            col[y] = d[y * w + x];
        }
        fy.process(&mut col);
        for y in 0..h {
            d[y * w + x] = col[y];
        }
    }
}
