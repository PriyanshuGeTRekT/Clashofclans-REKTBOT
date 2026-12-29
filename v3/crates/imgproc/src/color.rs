use crate::Img;
use std::sync::OnceLock;

pub fn gray(img: &Img) -> Img {
    if img.c == 1 {
        return img.clone();
    }
    let d = img.d.chunks_exact(img.c)
        .map(|p| ((p[0] as u32 * 3735 + p[1] as u32 * 19235 + p[2] as u32 * 9798 + (1 << 14)) >> 15) as u8).collect();
    Img { w: img.w, h: img.h, c: 1, d }
}

pub fn gray_to_bgr(img: &Img) -> Img {
    Img { w: img.w, h: img.h, c: 3, d: img.d.iter().flat_map(|&v| [v, v, v]).collect() }
}

/// Hue 0 to 179, saturation and value 0 to 255.
pub fn hsv(img: &Img) -> Img {
    static T: OnceLock<([i32; 256], [i32; 256])> = OnceLock::new();
    let (sdiv, hdiv) = T.get_or_init(|| {
        let (mut s, mut h) = ([0; 256], [0; 256]);
        for i in 1..256 {
            s[i] = ((255 << 12) as f64 / i as f64).round_ties_even() as i32;
            h[i] = ((180 << 12) as f64 / (6.0 * i as f64)).round_ties_even() as i32;
        }
        (s, h)
    });
    let mut d = Vec::with_capacity(img.w * img.h * 3);
    for p in img.d.chunks_exact(img.c) {
        let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
        let v = b.max(g).max(r);
        let diff = v - b.min(g).min(r);
        let s = (diff * sdiv[v as usize] + (1 << 11)) >> 12;
        let h = if v == r { g - b } else if v == g { b - r + 2 * diff } else { r - g + 4 * diff };
        let mut h = (h * hdiv[diff as usize] + (1 << 11)) >> 12;
        if h < 0 {
            h += 180;
        }
        d.extend_from_slice(&[h.min(255) as u8, s as u8, v as u8]);
    }
    Img { w: img.w, h: img.h, c: 3, d }
}

pub fn lab(img: &Img) -> Img {
    static T: OnceLock<(Vec<i32>, Vec<i32>, [i32; 9])> = OnceLock::new();
    let (gamma, cbrt, k) = T.get_or_init(|| {
        let gamma = (0..256).map(|i| {
            let x = i as f64 / 255.0;
            let y = if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
            (255.0 * 8.0 * y).round_ties_even() as i32
        }).collect();
        let cbrt = (0..3072).map(|i| {
            let x = i as f64 / (255.0 * 8.0);
            let y = if x < 0.008856 { x * 7.787 + 0.13793103448275862 } else { x.cbrt() };
            (32768.0 * y).round_ties_even() as i32
        }).collect();
        let m = [0.412453, 0.357580, 0.180423, 0.212671, 0.715160, 0.072169, 0.019334, 0.119193, 0.950227];
        let white = [0.950456, 1.0, 1.088754];
        let mut k = [0; 9];
        for i in 0..9 {
            k[i] = (4096.0 * m[i] / white[i / 3] as f64).round_ties_even() as i32;
        }
        (gamma, cbrt, k)
    });
    let mut d = Vec::with_capacity(img.w * img.h * 3);
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    for p in img.d.chunks_exact(img.c) {
        let (b, g, r) = (gamma[p[0] as usize], gamma[p[1] as usize], gamma[p[2] as usize]);
        let f = |i: usize| cbrt[((r * k[i] + g * k[i + 1] + b * k[i + 2] + 2048) >> 12) as usize];
        let (x, y, z) = (f(0), f(3), f(6));
        let half = 1 << 14;
        d.push(clamp((296 * y - ((16 * 255 * 32768 + 50) / 100) + half) >> 15));
        d.push(clamp((500 * (x - y) + 128 * 32768 + half) >> 15));
        d.push(clamp((200 * (y - z) + 128 * 32768 + half) >> 15));
    }
    Img { w: img.w, h: img.h, c: 3, d }
}

/// 255 where every channel lies between lo and hi (both included), else 0.
pub fn in_range(img: &Img, lo: &[i32], hi: &[i32]) -> Img {
    let d = img.d.chunks_exact(img.c)
        .map(|p| if p.iter().enumerate().all(|(i, &v)| (v as i32) >= lo[i] && (v as i32) <= hi[i]) { 255 } else { 0 })
        .collect();
    Img { w: img.w, h: img.h, c: 1, d }
}

/// hi above the limit, else lo: threshold(img, t, 255, 0) is THRESH_BINARY, (.., 0, 255) THRESH_BINARY_INV.
pub fn threshold(img: &Img, limit: u8, above: u8, below: u8) -> Img {
    img.map(|v| if v > limit { above } else { below })
}
