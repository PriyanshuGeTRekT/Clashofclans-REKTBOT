//! Reading prices, counters and words of the Build menu and of the windows behind it.
use core3::{ocr, paths, Area, Frame, Img, Pt, Rect, Tpl};
use imgproc::{gray, hsv, in_range, outer_boxes, resize, scale, threshold, Field, Interp};
use std::sync::OnceLock;

/// Pixels (blue, green, red) of an area for which this is true.
pub fn count(f: &Frame, area: Area, is: impl Fn(i32, i32, i32) -> bool) -> usize {
    f.crop(area).d.chunks_exact(3).filter(|p| is(p[0] as i32, p[1] as i32, p[2] as i32)).count()
}

/// Share of the pixels of a picture (0 to 1) for which this is true.
pub fn share(img: &Img, is: impl Fn(&[u8]) -> bool) -> f64 {
    if img.is_empty() { 0.0 } else { img.d.chunks_exact(img.c).filter(|p| is(p)).count() as f64 / (img.w * img.h) as f64 }
}

/// Red digits: the price can't be paid. Only ever ask this of the digits, the gold bar has orange-red edges.
pub fn is_red(f: &Frame, area: Area) -> bool {
    count(f, area, |b, g, r| r > 200 && g < 140 && b < 140) >= 25
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loot {
    Gold,
    Elixir,
    Dark,
}

impl Loot {
    pub fn name(self) -> &'static str {
        match self {
            Loot::Gold => "gold",
            Loot::Elixir => "elixir",
            Loot::Dark => "dark elixir",
        }
    }
}

/// The icon after a price. A magic item or an ore gives None.
pub fn icon(f: &Frame, area: Area, enough: usize, dark_too: bool) -> Option<Loot> {
    let gold = count(f, area, |b, g, r| r > 180 && g > 150 && b < 95);
    let elixir = count(f, area, |b, g, r| r > 145 && b > 150 && g < 115);
    let dark = if dark_too { count(f, area, |b, g, r| r < 90 && g < 90 && b < 110 && (r - b).abs() < 50) } else { 0 };
    let best = gold.max(elixir).max(dark);
    (best >= enough).then_some(if best == gold { Loot::Gold } else if best == elixir { Loot::Elixir } else { Loot::Dark })
}

/// Samples of the game's own digits, 20x28.
fn samples() -> &'static [(char, Img)] {
    static S: OnceLock<Vec<(char, Img)>> = OnceLock::new();
    S.get_or_init(|| {
        let mut files: Vec<_> = std::fs::read_dir(paths::app("templates/digits/cost")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        files.iter().filter_map(|p| {
            let t = Tpl::load(p, false)?;
            let digit = t.name.chars().next().filter(char::is_ascii_digit)?;
            Some((digit, resize(&t.img, 20, 28, Interp::Linear)))
        }).collect()
    })
}

/// How well a sample fits somewhere in a picture.
pub fn fit(field: &Field, sample: &Img) -> f32 {
    let m = field.scores(sample);
    if m.d.is_empty() { 0.0 } else { m.min_max().max }
}

/// The digit of a white-on-black glyph and its score.
pub fn digit(glyph: &Img) -> (char, f32) {
    let field = Field::new(&resize(glyph, 20, 28, Interp::Linear));
    samples().iter().map(|(c, s)| (*c, fit(&field, s))).fold(('?', 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

/// A price in white or red on a card, None when one of its digits is in doubt.
pub fn price(f: &Frame, area: Area) -> Option<i64> {
    let img = f.crop(area);
    let h = if img.is_empty() { return None } else { hsv(&img) };
    let text = img.d.chunks_exact(3).zip(h.d.chunks_exact(3)).map(|(p, h)| {
        let (g, r) = (p[1] as i32, p[2] as i32);
        if (h[2] > 200 && h[1] < 70) || (r > 200 && r - g > 70) { 255 } else { 0 }
    }).collect();
    number(Img { w: img.w, h: img.h, c: 1, d: text }).1
}

/// The same on the beige of a button, which only pure white and salmon stand out from. Also gives how many digits there
/// are, read or not.
pub fn price_on_beige(f: &Frame, area: Area) -> (usize, Option<i64>) {
    let img = f.crop(area);
    if img.is_empty() {
        return (0, None);
    }
    let text = img.d.chunks_exact(3).map(|p| if p.iter().all(|v| *v > 225) || is_salmon(p[0] as i32, p[1] as i32, p[2] as i32) { 255 } else { 0 }).collect();
    number(Img { w: img.w, h: img.h, c: 1, d: text })
}

pub fn is_salmon(b: i32, g: i32, r: i32) -> bool {
    r > 190 && r - g > 70 && r - b > 70
}

fn number(mask: Img) -> (usize, Option<i64>) {
    let mask = threshold(&scale(&mask, 2.0, 2.0, Interp::Linear), 180, 255, 0);
    let mut boxes: Vec<Rect> = outer_boxes(&mask).into_iter().filter(|b| b.h > 14 && b.w > 3).collect();
    boxes.sort_by_key(|b| b.x);
    let digits: Option<String> = boxes.iter().map(|b| digit(&mask.crop_rect(*b))).map(|(c, s)| (s >= 0.6).then_some(c)).collect();
    (boxes.len(), digits.and_then(|d| d.parse().ok()))
}

/// The first digit of "0/1" under a tab of the menu: how many are free.
pub fn free_of(f: &Frame, area: Area) -> Option<i64> {
    let mask = in_range(&hsv(&f.crop(area)), &[0, 0, 200], &[180, 60, 255]);
    let mut boxes: Vec<Rect> = outer_boxes(&mask).into_iter().filter(|b| (8..=30).contains(&b.h) && b.w > 2).collect();
    boxes.sort_by_key(|b| b.x);
    if boxes.len() < 3 {
        return None;
    }
    let (c, score) = digit(&mask.crop_rect(boxes[0]));
    c.to_digit(10).filter(|_| score >= 0.6).map(i64::from)
}

/// Words that stand on one line, with their place in the picture given.
pub struct Line {
    pub text: String,
    /// the least sure word, 0 to 100
    pub conf: f32,
    pub area: Area,
}

impl Line {
    pub fn centre(&self) -> Pt {
        ((self.area.0 + self.area.2) / 2, (self.area.1 + self.area.3) / 2)
    }
}

pub fn lines(img: &Img, psm: u32) -> Vec<Line> {
    let mut out: Vec<((u32, u32, u32), Line)> = vec![];
    for w in ocr::data(img, psm).into_iter().filter(|w| w.conf >= 35.0) {
        let a = (w.x, w.y, w.x + w.w, w.y + w.h);
        match out.iter_mut().find(|l| l.0 == w.line) {
            Some((_, l)) => {
                l.text = format!("{} {}", l.text, w.text);
                l.conf = l.conf.min(w.conf);
                l.area = (l.area.0.min(a.0), l.area.1.min(a.1), l.area.2.max(a.2), l.area.3.max(a.3));
            }
            None => out.push((w.line, Line { text: w.text, conf: w.conf, area: a })),
        }
    }
    out.into_iter().map(|l| l.1).collect()
}

/// The text of an area, read twice as large.
pub fn words(f: &Frame, area: Area, psm: u32) -> String {
    let img = f.crop(area);
    if img.is_empty() { String::new() } else { ocr::text(&scale(&img, 2.0, 2.0, Interp::Cubic), psm, &[]) }
}

/// Bright letters of an area as black on white, enlarged and with a rim, which the text reader likes best.
pub fn bright(f: &Frame, area: Area, value: u8, colour: u8, times: f64, rim: usize) -> Img {
    let h = hsv(&f.crop(area));
    let d = h.d.chunks_exact(3).map(|p| if p[2] > value && p[1] < colour { 0 } else { 255 }).collect();
    let m = Img { w: h.w, h: h.h, c: 1, d };
    if m.is_empty() { m } else { scale(&m, times, times, Interp::Linear).border(rim, 255) }
}

/// Grey picture of half the size, to see whether something moved.
pub fn small(f: &Frame, area: Area) -> Img {
    let g = f.grey().crop(area);
    if g.is_empty() { g } else { scale(&g, 0.5, 0.5, Interp::Area) }
}

/// Share of the pixels that differ between two such pictures.
pub fn changed(a: &Img, b: &Img) -> f64 {
    if (a.w, a.h) != (b.w, b.h) || a.is_empty() {
        return 1.0;
    }
    a.d.iter().zip(&b.d).filter(|(a, b)| a.abs_diff(**b) > 25).count() as f64 / a.d.len() as f64
}

/// Mean difference of an area between two screens.
pub fn differs(a: &Frame, b: &Frame, area: Area) -> f64 {
    let (a, b) = (gray(&a.crop(area)), gray(&b.crop(area)));
    if (a.w, a.h) == (b.w, b.h) && !a.is_empty() { a.absdiff(&b).mean() } else { 255.0 }
}
