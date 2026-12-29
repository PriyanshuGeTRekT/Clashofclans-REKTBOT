#![allow(dead_code)]
use core3::testing::*;
use core3::{Area, Img, Pt};

pub fn fill(s: &mut Img, a: Area, colour: [u8; 3]) {
    for y in a.1.max(0)..a.3.min(s.h as i32) {
        for x in a.0.max(0)..a.2.min(s.w as i32) {
            let i = (y as usize * s.w + x as usize) * 3;
            s.d[i..i + 3].copy_from_slice(&colour);
        }
    }
}

/// A saved colour picture out of a folder in templates.
pub fn picture(folder: &str, key: &str) -> Img {
    vision().group(folder).get(key).unwrap_or_else(|| panic!("no picture {folder}/{key}")).img.clone()
}

/// Paint a colour picture with its middle at this place.
pub fn put_colour(s: &mut Img, folder: &str, key: &str, middle: Pt) {
    let t = picture(folder, key);
    paint(s, &t, (middle.0 - t.w as i32 / 2, middle.1 - t.h as i32 / 2));
}

pub fn tapped_in(taps: &[Pt], a: Area) -> usize {
    taps.iter().filter(|t| (a.0..=a.2).contains(&t.0) && (a.1..=a.3).contains(&t.1)).count()
}
