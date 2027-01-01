//! Repair a button's picture after a game update redrew it. Buttons with words on them are found again by reading the
//! screen; the area around the words becomes the new picture, the old one goes to logs/selfheal_backup.
use crate::stamp;
use core3::{ocr, paths, say, Area, Bot, Frame};
use imgproc::{gray, Img};
use std::path::{Path, PathBuf};

struct Label {
    key: &'static str,
    words: &'static [&'static str],
    /// where the button lives
    area: Area,
    /// what belongs to the button around its words
    margin: (i32, i32),
}

const fn label(key: &'static str, words: &'static [&'static str], area: Area, margin: (i32, i32)) -> Label {
    Label { key, words, area, margin }
}

const LABELS: [Label; 9] = [
    label("army_button", &["edit", "army"], (0, 780, 420, 900), (14, 8)),
    label("attack_button", &["battle"], (0, 700, 220, 900), (10, 8)),
    label("build_button", &["build"], (1380, 700, 1600, 900), (10, 8)),
    label("shop_button_home", &["shop"], (1420, 380, 1600, 540), (10, 8)),
    label("return_home", &["return", "home"], (600, 680, 1000, 860), (14, 10)),
    label("end_battle", &["end", "battle"], (0, 610, 260, 730), (12, 8)),
    label("surrender_battle", &["surrender"], (0, 610, 260, 730), (12, 8)),
    label("next_button", &["next"], (1340, 560, 1600, 720), (12, 8)),
    label("okay_button", &["okay"], (380, 380, 1220, 760), (30, 14)),
];
const ALIKE: f64 = 0.72;
/// Words on buttons are about 20 pixels high; scraps of small text and lines are not.
const LOWEST_WORD: i32 = 10;
const AGAIN_SECONDS: f64 = 300.0;

pub fn can_heal(key: &str) -> bool {
    LABELS.iter().any(|l| l.key == key)
}

/// The area around all the wanted words, None when one of them is missing.
pub fn find_words(seen: &[ocr::Word], wanted: &[&str], alike: f64) -> Option<Area> {
    let mut all: Option<Area> = None;
    for w in wanted {
        let score = |s: &ocr::Word| ocr::alike(w, &s.text);
        let s = seen.iter().filter(|s| score(s) >= alike).max_by(|a, b| score(a).total_cmp(&score(b)))?;
        let a = (s.x, s.y, s.x + s.w, s.y + s.h);
        all = Some(all.map_or(a, |o| (o.0.min(a.0), o.1.min(a.1), o.2.max(a.2), o.3.max(a.3))));
    }
    all
}

/// White letters become dark and every colour light: the darkest channel of a green or red button is low.
fn dark_on_light(img: &Img) -> Img {
    let d = img.d.chunks_exact(img.c).map(|p| 255 - p.iter().copied().min().unwrap_or(0)).collect();
    Img { w: img.w, h: img.h, c: 1, d }
}

/// Where the button's picture has to be cut out of this screen.
pub fn locate(f: &Frame, key: &str) -> Option<Area> {
    let l = LABELS.iter().find(|l| l.key == key)?;
    let button = f.crop(l.area);
    let look = |i: &Img| {
        let seen: Vec<_> = ocr::words(i).into_iter().filter(|w| w.h >= LOWEST_WORD).collect();
        find_words(&seen, l.words, ALIKE)
    };
    let at = look(&button).or_else(|| look(&dark_on_light(&button)))?;
    let a = ((at.0 + l.area.0 - l.margin.0).max(0), (at.1 + l.area.1 - l.margin.1).max(0),
        (at.2 + l.area.0 + l.margin.0).min(f.w as i32), (at.3 + l.area.1 + l.margin.1).min(f.h as i32));
    (a.2 - a.0 >= 20 && a.3 - a.1 >= 12).then_some(a)
}

/// The file a picture was read from; a new one goes to the top of the templates folder.
fn picture_file(key: &str) -> PathBuf {
    fn look(dir: &Path, name: &str) -> Option<PathBuf> {
        let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
        entries.iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))).cloned()
            .or_else(|| entries.iter().filter(|p| p.is_dir()).find_map(|p| look(p, name)))
    }
    let (dir, name) = (paths::app("templates"), format!("{key}.png"));
    look(&dir, &name).unwrap_or_else(|| dir.join(name))
}

/// Learn the button's new look from this screen. True when a new picture is in use.
pub fn heal(b: &Bot, f: &Frame, key: &str) -> bool {
    let timer = format!("heal {key}");
    if !can_heal(key) || !b.due(&timer) {
        return false;
    }
    b.later(&timer, AGAIN_SECONDS);
    let Some(a) = locate(f, key) else {
        say!("[SELF-HEAL] The words of {key} were not found on the screen, its picture is left as it is");
        return false;
    };
    let new = gray(&f.crop(a));
    let file = picture_file(key);
    let backup = paths::data("logs/selfheal_backup").join(format!("{key}-{}.png", stamp(b.now(), "%Y%m%d-%H%M%S")));
    // the old picture is only replaced once it is safe
    let saved = (if file.exists() {
        std::fs::create_dir_all(backup.with_file_name("")).and_then(|_| std::fs::copy(&file, &backup)).map(|_| ())
    } else {
        Ok(())
    }).and_then(|_| paths::write_whole(&file, &new.png()));
    b.vision.learn(key, new);
    match saved {
        Ok(()) => say!("[SELF-HEAL] {key} learned again from the screen at {a:?}; the old picture is in logs/selfheal_backup"),
        Err(e) => say!("[SELF-HEAL] {key} learned again from the screen at {a:?}, until the bot is closed (it could not be saved: {e})"),
    }
    true
}
