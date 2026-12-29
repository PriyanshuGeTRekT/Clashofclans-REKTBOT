//! Template matching: TM_CCOEFF_NORMED and TM_CCORR_NORMED, with and without a mask.
use crate::{Img, Map};
use rayon::prelude::*;
use realfft::RealFftPlanner;
use rustfft::{num_complex::Complex, FftPlanner};
use std::cell::RefCell;
use std::sync::OnceLock;

/// The next length made of the factors 2, 3 and 5 only, and even: fast for the Fourier transform.
pub(crate) fn fast_len(n: usize) -> usize {
    (n.max(2)..).find(|&m| {
        let mut k = m;
        for f in [2, 3, 5] {
            while k % f == 0 {
                k /= f;
            }
        }
        k == 1 && m % 2 == 0
    }).unwrap()
}

/// A picture prepared for looking for many templates: sums and transform are worked out once.
pub struct Field {
    img: Img,
    /// sums over everything above and left, per channel, and of the squares
    sums: Vec<Vec<u64>>,
    squares: Vec<u64>,
    spectrum: OnceLock<Spectrum>,
}

struct Spectrum {
    w: usize,
    h: usize,
    /// per channel, column after column
    d: Vec<Vec<Complex<f32>>>,
}

thread_local! {
    static REAL: RefCell<RealFftPlanner<f32>> = RefCell::new(RealFftPlanner::new());
    static COMPLEX: RefCell<FftPlanner<f32>> = RefCell::new(FftPlanner::new());
}

/// Transform of the rows given (the missing ones below count as zero), column after column.
fn forward(rows: &[Vec<f32>], w: usize, h: usize) -> Vec<Complex<f32>> {
    let half = w / 2 + 1;
    let done: Vec<Vec<Complex<f32>>> = rows.par_iter().with_min_len(32).map(|r| {
        let fft = REAL.with(|p| p.borrow_mut().plan_fft_forward(w));
        let mut line = r.clone();
        line.resize(w, 0.0);
        let mut out = fft.make_output_vec();
        let _ = fft.process(&mut line, &mut out);
        out
    }).collect();
    let mut d = vec![Complex::new(0.0, 0.0); half * h];
    d.par_chunks_exact_mut(h).with_min_len(32).enumerate().for_each(|(x, col)| {
        for (y, row) in done.iter().enumerate() {
            col[y] = row[x];
        }
        COMPLEX.with(|p| p.borrow_mut().plan_fft_forward(h)).process(col);
    });
    d
}

impl Field {
    pub fn new(img: &Img) -> Field {
        let (w, h, c) = (img.w, img.h, img.c);
        let mut sums = vec![vec![0u64; (w + 1) * (h + 1)]; c];
        let mut squares = vec![0u64; (w + 1) * (h + 1)];
        for y in 0..h {
            let row = img.row(y);
            let mut sq = 0u64;
            let mut s = [0u64; 4];
            for x in 0..w {
                let (i, up) = ((y + 1) * (w + 1) + x + 1, y * (w + 1) + x + 1);
                for ch in 0..c {
                    let v = row[x * c + ch] as u64;
                    s[ch] += v;
                    sq += v * v;
                    sums[ch][i] = sums[ch][up] + s[ch];
                }
                squares[i] = squares[up] + sq;
            }
        }
        Field { img: img.clone(), sums, squares, spectrum: OnceLock::new() }
    }

    pub fn image(&self) -> &Img {
        &self.img
    }

    fn window(&self, table: &[u64], x: usize, y: usize, w: usize, h: usize) -> u64 {
        let n = self.img.w + 1;
        table[(y + h) * n + x + w] + table[y * n + x] - table[y * n + x + w] - table[(y + h) * n + x]
    }

    fn spectrum(&self) -> &Spectrum {
        // Not get_or_init: this work runs on the shared threads, and one of them could pick up another search that waits
        // for this very spectrum. Working it out twice now and then is harmless, waiting for oneself is not.
        if self.spectrum.get().is_none() {
            let _ = self.spectrum.set({
            let (w, h) = (fast_len(self.img.w), fast_len(self.img.h));
            let d = (0..self.img.c).map(|ch| {
                let one = self.img.channel(ch);
                let mean = one.mean() as f32;
                let rows: Vec<Vec<f32>> = (0..one.h).map(|y| one.row(y).iter().map(|&v| v as f32 - mean).collect()).collect();
                forward(&rows, w, h)
            }).collect();
            Spectrum { w, h, d }
            });
        }
        self.spectrum.get().expect("just set")
    }

    /// Score of the template at every place, -1 to 1 (TM_CCOEFF_NORMED). Empty when it does not fit.
    pub fn scores(&self, tpl: &Img) -> Map {
        let (iw, ih, c) = (self.img.w, self.img.h, self.img.c);
        assert_eq!(c, tpl.c, "picture and template need the same number of channels");
        if tpl.is_empty() || tpl.w > iw || tpl.h > ih {
            return Map::default();
        }
        let (w, h) = (iw - tpl.w + 1, ih - tpl.h + 1);
        let area = (tpl.w * tpl.h) as f64;
        let means: Vec<f64> = (0..c).map(|ch| tpl.d.iter().skip(ch).step_by(c).map(|&v| v as u64).sum::<u64>() as f64 / area).collect();
        let square: f64 = tpl.d.iter().map(|&v| v as u64 * v as u64).sum::<u64>() as f64;
        let norm = (square - means.iter().map(|m| m * m * area).sum::<f64>()).max(0.0);
        if norm / area < f64::EPSILON {
            return Map { w, h, d: vec![1.0; w * h] };
        }
        let norm = norm.sqrt();
        let direct = (w * h) as f64 * area * c as f64;
        let n = (fast_len(iw) * fast_len(ih)) as f64;
        let ready = if self.spectrum.get().is_some() { 0.6 } else { 1.0 };
        let top = if direct < 45.0 * n * n.log2() * (c as f64 + 1.0) / 2.0 * ready {
            self.direct(tpl, w, h, &means)
        } else {
            self.by_transform(tpl, w, h, &means)
        };
        let mut out = Map { w, h, d: top };
        out.d.par_chunks_exact_mut(w).with_min_len(64).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                let sq = self.window(&self.squares, x, y, tpl.w, tpl.h) as f64;
                let mean = self.sums.iter().map(|s| {
                    let s = self.window(s, x, y, tpl.w, tpl.h) as f64;
                    s * s / area
                }).sum::<f64>();
                let spread = (sq - mean).max(0.0);
                let t = if spread <= (10.0 * f32::EPSILON as f64 * sq).min(0.5) { 0.0 } else { spread.sqrt() * norm };
                *v = quotient(*v as f64, t);
            }
        });
        out
    }

    fn direct(&self, tpl: &Img, w: usize, h: usize, means: &[f64]) -> Vec<f32> {
        let c = self.img.c;
        let shifted: Vec<i16> = tpl.d.iter().map(|&v| v as i16 - 128).collect();
        let n = tpl.w * c;
        let mut out = vec![0f32; w * h];
        out.par_chunks_exact_mut(w).with_min_len((400_000 / (w * n * tpl.h).max(1)).max(1)).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                let mut sum = 0i64;
                for ty in 0..tpl.h {
                    let i = ((y + ty) * self.img.w + x) * c;
                    sum += dot(&self.img.d[i..i + n], &shifted[ty * n..(ty + 1) * n]) as i64;
                }
                let part: f64 = (0..c).map(|ch| self.window(&self.sums[ch], x, y, tpl.w, tpl.h) as f64 * (means[ch] - 128.0)).sum();
                *v = (sum as f64 - part) as f32;
            }
        });
        out
    }

    fn by_transform(&self, tpl: &Img, w: usize, h: usize, means: &[f64]) -> Vec<f32> {
        let s = self.spectrum();
        let c = self.img.c;
        let mut sum: Vec<Complex<f32>> = vec![];
        for ch in 0..c {
            let rows: Vec<Vec<f32>> = (0..tpl.h).map(|y| tpl.row(y).iter().skip(ch).step_by(c)
                .map(|&v| v as f32 - means[ch] as f32).collect()).collect();
            let t = forward(&rows, s.w, s.h);
            if ch == 0 {
                sum = s.d[0].iter().zip(&t).map(|(a, b)| a * b.conj()).collect();
            } else {
                sum.iter_mut().zip(s.d[ch].iter().zip(&t)).for_each(|(o, (a, b))| *o += a * b.conj());
            }
        }
        sum.par_chunks_exact_mut(s.h).with_min_len(32)
            .for_each(|col| COMPLEX.with(|p| p.borrow_mut().plan_fft_inverse(s.h)).process(col));
        let scale = 1.0 / (s.w * s.h) as f32;
        let half = s.w / 2 + 1;
        let mut out = vec![0f32; w * h];
        out.par_chunks_exact_mut(w).with_min_len(32).enumerate().for_each(|(y, row)| {
            let fft = REAL.with(|p| p.borrow_mut().plan_fft_inverse(s.w));
            let mut line: Vec<Complex<f32>> = (0..half).map(|x| sum[x * s.h + y]).collect();
            line[0].im = 0.0;
            line[half - 1].im = 0.0;
            let mut full = fft.make_output_vec();
            let _ = fft.process(&mut line, &mut full);
            for (v, f) in row.iter_mut().zip(&full) {
                *v = f * scale;
            }
        });
        out
    }
}

fn quotient(num: f64, t: f64) -> f32 {
    if num.abs() < t {
        (num / t) as f32
    } else if num.abs() < t * 1.125 {
        num.signum() as f32
    } else {
        0.0
    }
}

fn dot(a: &[u8], b: &[i16]) -> i32 {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        return unsafe { dot_avx2(a, b) };
    }
    a.iter().zip(b).map(|(&x, &y)| x as i32 * y as i32).sum()
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn dot_avx2(a: &[u8], b: &[i16]) -> i32 {
    use std::arch::x86_64::*;
    let n = a.len().min(b.len());
    let mut sum = _mm256_setzero_si256();
    let mut i = 0;
    while i + 16 <= n {
        let x = _mm256_cvtepu8_epi16(_mm_loadu_si128(a.as_ptr().add(i) as *const __m128i));
        let y = _mm256_loadu_si256(b.as_ptr().add(i) as *const __m256i);
        sum = _mm256_add_epi32(sum, _mm256_madd_epi16(x, y));
        i += 16;
    }
    let mut part = [0i32; 8];
    _mm256_storeu_si256(part.as_mut_ptr() as *mut __m256i, sum);
    part.iter().sum::<i32>() + (i..n).map(|i| a[i] as i32 * b[i] as i32).sum::<i32>()
}

/// cv2.matchTemplate(img, tpl, TM_CCOEFF_NORMED)
pub fn match_template(img: &Img, tpl: &Img) -> Map {
    Field::new(img).scores(tpl)
}

/// cv2.matchTemplate(img, tpl, TM_CCORR_NORMED)
pub fn match_plain(img: &Img, tpl: &Img) -> Map {
    if tpl.is_empty() || tpl.w > img.w || tpl.h > img.h {
        return Map::default();
    }
    let field = Field::new(img);
    let norm = (tpl.d.iter().map(|&v| v as u64 * v as u64).sum::<u64>() as f64).sqrt();
    let (w, h) = (img.w - tpl.w + 1, img.h - tpl.h + 1);
    let mut out = Map { w, h, d: field.direct(tpl, w, h, &vec![0.0; tpl.c]) };
    for y in 0..h {
        for x in 0..w {
            let sq = field.window(&field.squares, x, y, tpl.w, tpl.h) as f64;
            let v = &mut out.d[y * w + x];
            *v = quotient(*v as f64, sq.sqrt() * norm);
        }
    }
    out
}

/// TM_CCOEFF_NORMED where only the pixels with a mask above zero count.
pub fn match_masked(img: &Img, tpl: &Img, mask: &Img) -> Map {
    if tpl.is_empty() || tpl.w > img.w || tpl.h > img.h {
        return Map::default();
    }
    let c = img.c;
    let used: Vec<(usize, usize)> = (0..tpl.h).flat_map(|y| (0..tpl.w).map(move |x| (x, y)))
        .filter(|&(x, y)| mask.at(x, y) > 0).collect();
    let n = used.len().max(1) as f64;
    let mut t: Vec<f32> = Vec::with_capacity(used.len() * c);
    for &(x, y) in &used {
        t.extend(tpl.px(x, y).iter().map(|&v| v as f32));
    }
    let mut norm = 0f64;
    for ch in 0..c {
        let mean = t.iter().skip(ch).step_by(c).map(|&v| v as f64).sum::<f64>() / n;
        for v in t.iter_mut().skip(ch).step_by(c) {
            *v = (*v as f64 - mean) as f32;
            norm += *v as f64 * *v as f64;
        }
    }
    let norm = norm.sqrt();
    let (w, h) = (img.w - tpl.w + 1, img.h - tpl.h + 1);
    let offsets: Vec<usize> = used.iter().map(|&(x, y)| (y * img.w + x) * c).collect();
    let mut out = Map::new(w, h);
    out.d.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            let base = (y * img.w + x) * c;
            let (mut cross, mut sums, mut sq) = (0f32, [0u32; 4], 0u64);
            for (i, off) in offsets.iter().enumerate() {
                for ch in 0..c {
                    let p = img.d[base + off + ch];
                    cross += p as f32 * t[i * c + ch];
                    sums[ch] += p as u32;
                    sq += p as u64 * p as u64;
                }
            }
            let spread = sq as f64 - sums[..c].iter().map(|&s| s as f64 * s as f64 / n).sum::<f64>();
            *v = quotient(cross as f64, spread.max(0.0).sqrt() * norm);
        }
    });
    out
}
