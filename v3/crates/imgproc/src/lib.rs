//! Image functions with OpenCV's results, without OpenCV. Pictures are 8 bit, rows top to bottom, colour as BGR.
mod color;
mod contours;
mod filter;
mod matching;
mod resize;

pub use color::*;
pub use contours::*;
pub use filter::*;
pub use matching::*;
pub use resize::*;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    /// channels: 1 (grey or mask), 3 (BGR) or 4 (BGRA)
    pub c: usize,
    pub d: Vec<u8>,
}

/// One number per pixel, for example the score of a template at every place.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Map {
    pub w: usize,
    pub h: usize,
    pub d: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MinMax {
    pub min: f32,
    pub max: f32,
    pub min_at: (i32, i32),
    pub max_at: (i32, i32),
}

impl Img {
    pub fn new(w: usize, h: usize, c: usize) -> Img {
        Img { w, h, c, d: vec![0; w * h * c] }
    }

    pub fn filled(w: usize, h: usize, v: u8) -> Img {
        Img { w, h, c: 1, d: vec![v; w * h] }
    }

    pub fn is_empty(&self) -> bool {
        self.d.is_empty()
    }

    pub fn row(&self, y: usize) -> &[u8] {
        let n = self.w * self.c;
        &self.d[y * n..(y + 1) * n]
    }

    pub fn px(&self, x: usize, y: usize) -> &[u8] {
        let i = (y * self.w + x) * self.c;
        &self.d[i..i + self.c]
    }

    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.d[(y * self.w + x) * self.c]
    }

    /// The part (x1, y1, x2, y2) of the picture. Whatever lies outside is left out, so the result can be empty.
    pub fn crop(&self, r: (i32, i32, i32, i32)) -> Img {
        let x1 = r.0.clamp(0, self.w as i32) as usize;
        let y1 = r.1.clamp(0, self.h as i32) as usize;
        let x2 = (r.2.clamp(0, self.w as i32) as usize).max(x1);
        let y2 = (r.3.clamp(0, self.h as i32) as usize).max(y1);
        let mut d = Vec::with_capacity((x2 - x1) * (y2 - y1) * self.c);
        for y in y1..y2 {
            d.extend_from_slice(&self.row(y)[x1 * self.c..x2 * self.c]);
        }
        Img { w: x2 - x1, h: y2 - y1, c: self.c, d }
    }

    pub fn crop_rect(&self, r: Rect) -> Img {
        self.crop((r.x, r.y, r.x + r.w, r.y + r.h))
    }

    pub fn channel(&self, i: usize) -> Img {
        Img { w: self.w, h: self.h, c: 1, d: self.d.iter().skip(i).step_by(self.c).copied().collect() }
    }

    pub fn mean(&self) -> f64 {
        if self.d.is_empty() {
            return f64::NAN;
        }
        self.d.iter().map(|&v| v as u64).sum::<u64>() as f64 / self.d.len() as f64
    }

    /// Share of the values above zero (0 for an empty picture).
    pub fn fill_ratio(&self) -> f64 {
        if self.d.is_empty() {
            return 0.0;
        }
        self.d.iter().filter(|&&v| v > 0).count() as f64 / self.d.len() as f64
    }

    pub fn border(&self, n: usize, v: u8) -> Img {
        let mut out = Img { w: self.w + 2 * n, h: self.h + 2 * n, c: self.c, d: vec![] };
        out.d = vec![v; out.w * out.h * out.c];
        for y in 0..self.h {
            let i = ((y + n) * out.w + n) * self.c;
            out.d[i..i + self.w * self.c].copy_from_slice(self.row(y));
        }
        out
    }

    pub fn map(&self, f: impl Fn(u8) -> u8) -> Img {
        Img { w: self.w, h: self.h, c: self.c, d: self.d.iter().map(|&v| f(v)).collect() }
    }

    pub fn invert(&self) -> Img {
        self.map(|v| 255 - v)
    }

    fn zip(&self, o: &Img, f: impl Fn(u8, u8) -> u8) -> Img {
        assert_eq!((self.w, self.h, self.c), (o.w, o.h, o.c), "pictures of different size");
        Img { w: self.w, h: self.h, c: self.c, d: self.d.iter().zip(&o.d).map(|(&a, &b)| f(a, b)).collect() }
    }

    pub fn absdiff(&self, o: &Img) -> Img {
        self.zip(o, |a, b| a.abs_diff(b))
    }

    pub fn or(&self, o: &Img) -> Img {
        self.zip(o, |a, b| a | b)
    }

    pub fn and(&self, o: &Img) -> Img {
        self.zip(o, |a, b| a & b)
    }

    pub fn decode(bytes: &[u8]) -> Option<Img> {
        let pic = image::load_from_memory(bytes).ok()?;
        let (w, h) = (pic.width() as usize, pic.height() as usize);
        let mut d = pic.to_rgb8().into_raw();
        d.chunks_exact_mut(3).for_each(|p| p.swap(0, 2));
        Some(Img { w, h, c: 3, d })
    }

    pub fn decode_with_alpha(bytes: &[u8]) -> Option<Img> {
        let pic = image::load_from_memory(bytes).ok()?;
        if !pic.color().has_alpha() {
            return Img::decode(bytes);
        }
        let (w, h) = (pic.width() as usize, pic.height() as usize);
        let mut d = pic.to_rgba8().into_raw();
        d.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        Some(Img { w, h, c: 4, d })
    }

    pub fn load(path: &std::path::Path) -> Option<Img> {
        Img::decode(&std::fs::read(path).ok()?)
    }

    /// Red, green and blue of every dot.
    pub fn rgb_bytes(&self) -> Vec<u8> {
        match self.c {
            1 => self.d.iter().flat_map(|v| [*v; 3]).collect(),
            n => self.d.chunks_exact(n).flat_map(|p| [p[2], p[1], p[0]]).collect(),
        }
    }

    fn rgb(&self) -> (Vec<u8>, image::ExtendedColorType) {
        let mut d = self.d.clone();
        match self.c {
            1 => (d, image::ExtendedColorType::L8),
            3 => {
                d.chunks_exact_mut(3).for_each(|p| p.swap(0, 2));
                (d, image::ExtendedColorType::Rgb8)
            }
            _ => {
                d.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
                (d, image::ExtendedColorType::Rgba8)
            }
        }
    }

    pub fn png(&self) -> Vec<u8> {
        use image::ImageEncoder;
        let (d, kind) = self.rgb();
        let mut out = vec![];
        let _ = image::codecs::png::PngEncoder::new(&mut out).write_image(&d, self.w as u32, self.h as u32, kind);
        out
    }

    pub fn jpeg(&self, quality: u8) -> Vec<u8> {
        use image::ImageEncoder;
        let (d, kind) = self.rgb();
        let mut out = vec![];
        let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .write_image(&d, self.w as u32, self.h as u32, kind);
        out
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.png())
    }
}

impl Map {
    pub fn new(w: usize, h: usize) -> Map {
        Map { w, h, d: vec![0.0; w * h] }
    }

    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.d[y * self.w + x]
    }

    /// Lowest and highest value with their places; the first one in reading order when several are equal.
    pub fn min_max(&self) -> MinMax {
        let (mut lo, mut hi, mut li, mut hi_i) = (f32::INFINITY, f32::NEG_INFINITY, 0usize, 0usize);
        for (i, &v) in self.d.iter().enumerate() {
            if v < lo {
                lo = v;
                li = i;
            }
            if v > hi {
                hi = v;
                hi_i = i;
            }
        }
        let w = self.w.max(1);
        let at = |i: usize| ((i % w) as i32, (i / w) as i32);
        MinMax { min: lo, max: hi, min_at: at(li), max_at: at(hi_i) }
    }

    /// Every place with at least this value, in reading order.
    pub fn places(&self, threshold: f32) -> Vec<(i32, i32, f32)> {
        let w = self.w.max(1);
        self.d.iter().enumerate().filter(|(_, &v)| v >= threshold)
            .map(|(i, &v)| ((i % w) as i32, (i / w) as i32, v)).collect()
    }

    /// Set a rectangle, both corners included, as cv2.rectangle(..., -1) does.
    pub fn blank(&mut self, a: (i32, i32), b: (i32, i32), v: f32) {
        for y in a.1.max(0)..=b.1.min(self.h as i32 - 1) {
            for x in a.0.max(0)..=b.0.min(self.w as i32 - 1) {
                self.d[y as usize * self.w + x as usize] = v;
            }
        }
    }
}

/// Python's round(): halves go to the even number. OpenCV's cvRound does the same.
pub fn round_even(v: f64) -> i64 {
    v.round_ties_even() as i64
}

/// The picture scaled and cut so that it fills `w` x `h`. `down`: which part of the height stays when it is too
/// high (0 the top, 1 the bottom). `flip`: mirrored.
pub fn cover(img: &Img, w: usize, h: usize, down: f64, flip: bool) -> Img {
    let (w, h) = (w.max(1), h.max(1));
    let by = (w as f64 / img.w as f64).max(h as f64 / img.h as f64);
    let (cw, ch) = (((w as f64 / by).round() as usize).clamp(1, img.w), ((h as f64 / by).round() as usize).clamp(1, img.h));
    let (x, y) = ((img.w - cw) / 2, ((img.h - ch) as f64 * down) as usize);
    let part = img.crop((x as i32, y as i32, (x + cw) as i32, (y + ch) as i32));
    let mut out = resize(&part, w, h, if by < 1.0 { Interp::Area } else { Interp::Linear });
    if flip {
        let c = out.c;
        for row in out.d.chunks_exact_mut(w * c) {
            for i in 0..w / 2 {
                for k in 0..c {
                    row.swap(i * c + k, (w - 1 - i) * c + k);
                }
            }
        }
    }
    out
}
