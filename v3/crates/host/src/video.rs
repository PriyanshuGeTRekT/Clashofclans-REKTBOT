//! A picture taken from a screen recording. On some emulators the Supercell ID window is missing from screenshots:
//! Android says it is in front, yet they show the page behind it. A recording has it. It takes about two seconds,
//! so it is only for that window.
use core3::device::{service, Adb, Device};
use core3::{say, Img, Res};
use imgproc::{resize, Interp};
use rust_h264::{decoder::Decoder, nal::parse_annex_b};
use std::io::Read;
use std::sync::Arc;

/// The emulator with the recording added: use this as the bot's device.
pub struct Phone(pub Arc<Adb>);

impl Device for Phone {
    fn screenshot(&self) -> Res<Img> {
        self.0.screenshot()
    }

    fn input(&self, commands: &str) -> Res<()> {
        self.0.input(commands)
    }

    fn shell(&self, command: &str) -> String {
        self.0.shell(command)
    }

    fn pinch(&self, from: [(i32, i32); 2], to: [(i32, i32); 2], steps: i32) -> bool {
        self.0.pinch(from, to, steps)
    }

    fn drag(&self, from: (i32, i32), to: (i32, i32), seconds: f64) -> bool {
        self.0.drag(from, to, seconds)
    }

    fn recorded(&self) -> Option<Img> {
        let img = recorded_frame(&self.0.serial())?;
        // some emulators record at another size than the screen has
        match self.0.screenshot() {
            Ok(s) if (s.w, s.h) != (img.w, img.h) => Some(resize(&img, s.w, s.h, Interp::Linear)),
            _ => Some(img),
        }
    }
}

/// The last picture of a short recording, as large as it was recorded.
pub fn recorded_frame(serial: &str) -> Option<Img> {
    // a recording of one second fails now and then
    for seconds in [1, 2] {
        let video = read(serial, &format!("screenrecord --output-format=h264 --time-limit {seconds} - 2>/dev/null"));
        if let Some(img) = last_picture(&video) {
            return Some(img);
        }
    }
    // a screenrecord that can only write files
    let file = "/sdcard/crb_frame.mp4";
    let film = read(serial, &format!("screenrecord --time-limit 2 {file} >/dev/null 2>&1; cat {file}; rm -f {file}"));
    let img = from_mp4(&film).and_then(|v| last_picture(&v));
    if img.is_none() {
        say!("[ADB] The screen recording gave no picture");
    }
    img
}

fn read(serial: &str, command: &str) -> Vec<u8> {
    let mut d = vec![];
    if let Err(e) = service(serial, &format!("exec:{command}"), 20.0).and_then(|mut s| s.read_to_end(&mut d)) {
        say!("[ADB] The screen recording failed: {e}");
    }
    d
}

/// Decode raw H.264 and give the last whole picture.
pub fn last_picture(video: &[u8]) -> Option<Img> {
    if video.len() < 100 {
        return None;
    }
    // the data comes from another program: whatever is wrong with it must not end the bot
    let frame = std::panic::catch_unwind(|| {
        let (mut decoder, mut last) = (Decoder::new(), None);
        for part in parse_annex_b(video) {
            match decoder.decode_nal(&part) {
                Ok(f) => last = f.or(last),
                Err(_) => return last, // cut off in the middle of a picture
            }
        }
        decoder.flush().or(last)
    }).ok()??;
    let (w, h, cw) = (frame.width as usize, frame.height as usize, frame.chroma_width() as usize);
    if frame.bit_depth != 8 || w == 0 || frame.y.len() < w * h || frame.u.len() < cw * h.div_ceil(2) || frame.v.len() < frame.u.len() {
        return None;
    }
    Some(to_bgr(&frame.y, &frame.u, &frame.v, w, h, cw))
}

/// BT.601 with video levels, the colours the saved account pictures were made with.
fn to_bgr(y: &[u8], u: &[u8], v: &[u8], w: usize, h: usize, cw: usize) -> Img {
    let mut out = Img::new(w, h, 3);
    for (i, p) in out.d.chunks_exact_mut(3).enumerate() {
        let c = i / w / 2 * cw + i % w / 2;
        let l = 1.164_383 * (y[i] as f32 - 16.0);
        let (u, v) = (u[c] as f32 - 128.0, v[c] as f32 - 128.0);
        for (p, v) in p.iter_mut().zip([l + 2.017_232 * u, l - 0.391_762 * u - 0.812_968 * v, l + 1.596_027 * v]) {
            *p = v.round() as u8; // a cast from f32 stays within 0 to 255
        }
    }
    out
}

/// The H.264 inside an mp4 file. Only for files as screenrecord writes them: the pictures lie one after the other,
/// each part with its length in four bytes.
fn from_mp4(film: &[u8]) -> Option<Vec<u8>> {
    let number = |at: usize, n: usize| Some(film.get(at..at + n)?.iter().fold(0usize, |v, b| v << 8 | *b as usize));
    let mut out = vec![];
    let mut add = |part: &[u8]| {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(part);
    };
    // "avcC": version, profile, compatibility, level, length size, then the two headers the decoder needs first
    let mut at = film.windows(4).position(|w| w == b"avcC")? + 9;
    for mask in [0x1f, 0xff] {
        let count = number(at, 1)? & mask;
        at += 1;
        for _ in 0..count {
            let n = number(at, 2)?;
            add(film.get(at + 2..at + 2 + n)?);
            at += 2 + n;
        }
    }
    let mut top = 0;
    while let (Some(size), Some(name)) = (number(top, 4), film.get(top + 4..top + 8)) {
        let (head, size) = match size {
            1 => (16, number(top + 8, 8)?),
            0 => (8, film.len() - top),
            n => (8, n),
        };
        if name == b"mdat" {
            let (mut at, end) = (top + head, top.saturating_add(size).min(film.len()));
            while let Some(n) = number(at, 4).filter(|n| *n > 0 && at + 4 + n <= end) {
                add(&film[at + 4..at + 4 + n]);
                at += 4 + n;
            }
        }
        top = top.checked_add(size.max(8))?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO: &[u8] = include_bytes!("../tests/data/colours.h264");
    const FILM: &[u8] = include_bytes!("../tests/data/colours.mp4");

    /// Three stripes (red, green, blue) with a white square that is 40 pixels further right in every picture.
    fn check(img: &Img, square: usize) {
        assert_eq!((img.w, img.h), (320, 180));
        let near = |x: usize, y: usize, want: [i32; 3]| {
            let p = img.px(x, y);
            assert!(p.iter().zip(want).all(|(a, b)| (*a as i32 - b).abs() < 14), "{x},{y}: {p:?} is not {want:?}");
        };
        near(300, 20, [0, 0, 255]);
        near(300, 90, [0, 255, 0]);
        near(300, 160, [255, 0, 0]);
        near(square * 40 + 10, 90, [255, 255, 255]);
        near(square * 40 + 60, 90, [0, 255, 0]);
    }

    #[test]
    fn the_last_picture_of_a_recording() {
        check(&last_picture(VIDEO).unwrap(), 5);
    }

    #[test]
    fn the_same_from_a_file() {
        check(&from_mp4(FILM).and_then(|v| last_picture(&v)).unwrap(), 5);
    }

    #[test]
    fn a_recording_that_was_cut_off() {
        // the last picture is damaged: the one before it counts, or nothing
        for cut in [1, 5, 20, 60] {
            if let Some(img) = last_picture(&VIDEO[..VIDEO.len() - cut]) {
                assert_eq!((img.w, img.h), (320, 180));
            }
        }
        for bad in [&b""[..], b"/system/bin/sh: screenrecord: not found", &[0; 5000], &[0, 0, 0, 1, 0x65].repeat(50)] {
            assert!(last_picture(bad).is_none());
            assert!(from_mp4(bad).is_none());
        }
        let _ = from_mp4(&FILM[..FILM.len() / 2]);
    }
}
