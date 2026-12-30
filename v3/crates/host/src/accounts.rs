//! The villages of one Supercell ID: finding them in the game's account list, and changing from one to another.
//! An account is known by a small picture of its name on that list, saved in `profiles/<name>/profile.png`.
use core3::{actions, config, lost, ocr, paths, points as p, say, Bot, Frame, Img, Res};
use imgproc::{blobs, gray, hsv, match_template, open, resize, scale, threshold, Interp};
use serde_json::{json, Map, Value};

const MOST: usize = 100;
const SCROLL_UP: (i32, i32, i32, i32, i32) = (1133, 187, 1152, 773, 600);
const SCROLL_DOWN: (i32, i32, i32, i32, i32) = (1152, 773, 1133, 187, 600);
const SCROLL_HALF: (i32, i32, i32, i32, i32) = (1152, 640, 1140, 340, 600);

// ---- the saved list ----

/// Every saved account in its order, and whether the bot plays it.
pub fn all() -> Vec<(String, bool)> {
    // once is enough: the window asks for this list again and again
    static SAID: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let text = std::fs::read_to_string(paths::data("profiles/active_profiles.json")).unwrap_or_default();
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    v["profiles"].as_object().into_iter().flatten().filter(|(n, _)| {
        let there = paths::data("profiles").join(n).is_dir();
        if !there && SAID.lock().unwrap_or_else(|e| e.into_inner()).insert(n.to_string()) {
            say!("[PROFILES] The folder of {n} is missing");
        }
        there
    }).map(|(n, on)| (n.clone(), on.as_bool() != Some(false))).collect()
}

pub fn enabled() -> Vec<String> {
    all().into_iter().filter(|a| a.1).map(|a| a.0).collect()
}

pub fn calibrated() -> usize {
    all().len()
}

/// Save the order of the accounts and which of them are played.
pub fn save_list(list: &[(String, bool)]) -> std::io::Result<()> {
    let names: String = list.iter().map(|a| a.0.clone() + "\n").collect();
    paths::write_whole(&paths::data("profiles/order.txt"), names.as_bytes())?;
    let on: Map<String, Value> = list.iter().map(|(n, on)| (n.clone(), json!(on))).collect();
    paths::write_whole(&paths::data("profiles/active_profiles.json"), serde_json::to_string_pretty(&json!({"profiles": on}))?.as_bytes())
}

/// Forget every account with its settings, after the user agreed to that. The main settings stay.
pub fn forget_all() -> std::io::Result<()> {
    save_list(&[])?;
    for dir in std::fs::read_dir(paths::data("profiles"))?.flatten().map(|e| e.path()) {
        if dir.is_dir() && ["config.json", "profile.png"].iter().any(|f| dir.join(f).is_file()) {
            std::fs::remove_dir_all(dir)?;
        }
    }
    Ok(())
}

/// The words of a name as the name of a folder. Empty when nothing of it is left.
pub fn clean_name(text: &str) -> String {
    let kept: String = text.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace()).collect();
    kept.split_whitespace().collect::<Vec<_>>().join("_")
}

/// Give an account another name. Its settings, its place in the list and the start account go with it.
pub fn rename(old: &str, new: &str) -> Result<String, String> {
    let new = clean_name(new);
    let mut list = all();
    let Some(entry) = list.iter_mut().find(|a| a.0 == old) else { return Err(format!("There is no account {old}")) };
    if new.is_empty() {
        return Err("A name needs letters or digits".into());
    }
    if new == old {
        return Ok(new);
    }
    let dir = |n: &str| paths::data("profiles").join(n);
    if dir(&new).exists() {
        return Err(format!("There is an account {new} already"));
    }
    std::fs::rename(dir(old), dir(&new)).map_err(|e| format!("The folder could not be renamed: {e}"))?;
    entry.0 = new.clone();
    if let Err(e) = save_list(&list) {
        let _ = std::fs::rename(dir(&new), dir(old));
        return Err(format!("The list of accounts could not be saved: {e}"));
    }
    if config::load(None).text("START_PROFILE").trim() == old {
        config::change("START_PROFILE", json!(new), None).map_err(|e| e.to_string())?;
    }
    Ok(new)
}

// ---- looking at the list ----

/// What this emulator needed before.
#[derive(Default)]
struct Seen {
    /// the list is not in screenshots here, only in recordings
    recorder: bool,
}

/// Is this the account list of Supercell ID?
pub fn is_list(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "profile_screen", 0.8, (0, 0, f.w as i32 / 2, f.h as i32)).is_some()
}

/// A picture and whether it shows the account list: a screenshot where that works, else one from a recording.
/// `known`: the list is open, so cards alone are enough.
fn look(b: &Bot, known: bool) -> Res<(Frame, bool)> {
    let shows = |f: &Frame| is_list(b, f) || (known && !cards(b, f).is_empty());
    let recorder = b.kept(|s: &mut Seen| s.recorder);
    let mut f = None;
    if !recorder {
        let shot = b.grab()?;
        if shows(&shot) {
            return Ok((shot, true));
        }
        f = Some(shot);
    }
    b.ctl.check()?;
    let Some(film) = b.dev.recorded().map(Frame::new) else { return Ok((f.map_or_else(|| b.grab(), Ok)?, false)) };
    let shown = shows(&film);
    if shown && !recorder {
        say!("[PROFILES] The account list is not in screenshots on this emulator, reading it from a screen recording instead");
        b.kept(|s: &mut Seen| s.recorder = true);
    }
    Ok((film, shown))
}

/// A card on the list. The marker is its left edge.
struct Card {
    y: i32,
    img: Img,
}

fn cards(b: &Bot, f: &Frame) -> Vec<Card> {
    let mut found = b.vision.get("profile_box").map(|t| f.all(&t.img, f.whole(), 0.85, t.img.w as i32 * 3 / 5, t.img.h as i32 * 3 / 5)).unwrap_or_default();
    found.sort_by_key(|h| h.y);
    found.iter().map(|h| Card { y: h.y, img: f.crop((h.x, h.y + 11, h.x + h.w + 440, h.y + h.h + 11)) }).filter(|c| !c.img.is_empty()).collect()
}

/// Lines of text right of the picture on a card.
fn text_lines(card: &Img) -> usize {
    if card.w < 240 {
        return 0;
    }
    // right of the small game icon in front of the village name; the smallest line is light grey
    let g = gray(&card.crop((175, 0, 460, card.h as i32)));
    let (mut lines, mut height) = (0, 0);
    for y in 0..=g.h {
        if y < g.h && g.row(y).iter().filter(|p| **p < 200).count() >= 6 {
            height += 1;
        } else {
            lines += (9..=40).contains(&height) as usize;
            height = 0;
        }
    }
    lines
}

fn read_text(img: &Img, psm: u32) -> String {
    ocr::text(&gray(&scale(img, 2.0, 2.0, Interp::Cubic)), psm, &[])
}

/// The card "Log in to Supercell ID" under the accounts looks like one of them.
fn is_login_card(f: &Frame, c: &Card, words: bool) -> bool {
    // an account has three lines (its name, the village, "Town Hall: 5"), also when it has no league yet
    let lines = text_lines(&c.img);
    if lines >= 3 {
        return false;
    }
    if words {
        let text = read_text(&c.img, 6).to_lowercase();
        if text.contains("log in") || text.contains("supercell") {
            return true;
        }
        // its words can be in another language or not readable, but then it is a single line
        if lines == 2 {
            return false;
        }
    }
    // accounts have the badge of their league on the right
    let badge = f.crop((1440, (c.y - 10).max(0), 1555, c.y + 170));
    !badge.is_empty() && hsv(&badge).d.chunks_exact(3).filter(|p| p[1] > 70 && p[2] > 70).count() < 60
}

/// Dark lettering as white on black.
fn ink(g: &Img) -> Img {
    open(&threshold(g, 110, 0, 255), 2, 2)
}

/// First and last of the numbers whose value is over the limit, and only of the first group: a gap of more than three
/// ends it.
fn first_line(sums: &[usize]) -> Option<(usize, usize)> {
    let limit = *sums.iter().max()? as f64 * 0.2;
    let mut rows = sums.iter().enumerate().filter(|(_, s)| **s as f64 > limit).map(|r| r.0);
    let first = rows.next()?;
    Some((first, rows.take_while({
        let mut last = first;
        move |r| std::mem::replace(&mut last, *r) + 3 >= *r
    }).last().unwrap_or(first)))
}

/// Where the name stands on a card: right of the picture, above the middle.
fn name_place(card: &Img) -> (i32, i32, i32) {
    let w = card.w as i32;
    let left = 150.min((w / 4).max(105));
    (left, (left + 80).max(w - 20), 50.min(card.h as i32))
}

/// The part of a card with the name of the account, cut out closely.
fn name_region(card: &Img) -> Option<Img> {
    let (left, right, band) = name_place(card);
    let mask = ink(&gray(&card.crop((left, 0, right, band))));
    let rows: Vec<usize> = (0..mask.h).map(|y| mask.row(y).iter().filter(|p| **p > 0).count()).collect();
    let (first, last) = first_line(&rows)?;
    if first as i32 >= (band * 58 / 100).max(1) {
        return None;
    }
    let y1 = (first as i32 - 8).max(0);
    let mut y2 = (last as i32 + 4).min(band);
    if y2 - y1 < 22 {
        y2 = (y1 + 26).min(band);
    }
    let mask = ink(&gray(&card.crop((left, y1, right, y2))));
    // the edge of the picture beside the name is no letter
    let (list, number) = blobs(&mask, true);
    let edge = 10.max(mask.w as i32 / 18);
    let keep: Vec<bool> = list.iter().map(|b| b.rect.x > edge || (b.area >= 300 && b.rect.w as f64 >= mask.w as f64 * 0.12)).collect();
    let mut columns = vec![0usize; mask.w];
    for (i, n) in number.iter().enumerate().filter(|(_, n)| **n > 0) {
        columns[i % mask.w] += keep[*n as usize - 1] as usize;
    }
    let limit = (columns.iter().max().copied().unwrap_or(0) as f64 * 0.22).max(0.5);
    let dark = |n: &usize| *n as f64 >= limit;
    let (x1, x2) = match (columns.iter().position(dark), columns.iter().rposition(dark)) {
        (Some(a), Some(z)) => ((left + a as i32 - 8).max(0), left + z as i32 + 8),
        _ => (left, right),
    };
    Some(card.crop((x1, y1, x2, y2))).filter(|r| !r.is_empty())
}

/// How alike two pictures of names are, 1 for the same.
fn alike(new: &Img, known: &Img) -> f32 {
    let new = if (new.w, new.h) == (known.w, known.h) { new.clone() } else { resize(new, known.w, known.h, Interp::Area) };
    match_template(&new, known).d.first().copied().filter(|s| s.is_finite()).unwrap_or(0.0)
}

/// An account found on the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// what was read of its name, may be empty
    pub name: String,
    /// the picture it is known by
    pub picture: Img,
}

/// The accounts on this picture of the list, from top to bottom. `skip` says which pictures are known already, so
/// their names are not read again. The second number counts the cards that are no accounts.
fn read_list(b: &Bot, f: &Frame, words: bool, mut skip: impl FnMut(&Img) -> bool) -> (Vec<Found>, usize) {
    let (mut found, mut refused) = (vec![], 0);
    for c in cards(b, f) {
        if is_login_card(f, &c, words) {
            say!("[PROFILES] Card at y={} skipped: looks like the \"Log in to Supercell ID\" card", c.y);
            refused += 1;
            continue;
        }
        let close = name_region(&c.img);
        let (left, right, band) = name_place(&c.img);
        let picture = close.clone().unwrap_or_else(|| c.img.crop((left, 0, right, band)));
        if picture.is_empty() {
            say!("[PROFILES] Card at y={} skipped: no name found on it", c.y);
            refused += 1;
        } else if !skip(&picture) {
            let name = close.filter(|_| words).map(|r| clean_name(&read_text(&r, 7))).unwrap_or_default();
            found.push(Found { name, picture });
        }
    }
    (found, refused)
}

/// The accounts on a picture of the list.
pub fn on_list(b: &Bot, f: &Frame) -> Vec<Found> {
    read_list(b, f, ocr::program().is_some(), |_| false).0
}

fn open_list(b: &Bot) -> Res<()> {
    b.tap(p::HOME_OPEN_SETTINGS)?;
    b.wait(1.2)?;
    b.tap(p::HOME_SETTINGS_TAB)?;
    b.wait(0.8)?;
    b.tap(p::HOME_OPEN_PROFILES)
}

fn close_list(b: &Bot) -> Res<()> {
    b.tap(p::HOME_CLOSE_PROFILES)?;
    b.wait(1.0)?;
    b.tap(p::HOME_CLOSE_SETTINGS)?;
    b.wait(1.0)
}

fn free_name(name: &str, words: bool, used: &[(String, bool)]) -> String {
    let free = |n: &String| !used.iter().any(|a| a.0 == *n) && !paths::data("profiles").join(n).exists();
    if name.is_empty() || name == "unknown" {
        let base = if words { "unknown" } else { "account" };
        return (1..).map(|i| format!("{base}{i}")).find(free).unwrap_or_default();
    }
    std::iter::once(name.to_string()).chain((2..).map(|i| format!("{name}_{i}"))).find(free).unwrap_or_default()
}

/// Find accounts on the list until `count` are known, and save them. Accounts that are saved already stay as they are.
/// `ask` shows a text and waits for Continue; false means nobody is there to answer, and the search ends.
/// Gives how many accounts are known afterwards.
pub fn calibrate(b: &Bot, count: usize, ask: &mut dyn FnMut(&str, &[String]) -> Res<bool>) -> Res<usize> {
    let target = count.min(MOST);
    let mut list = all();
    let words = ocr::program().is_some();
    if !words {
        say!("[PROFILES] Tesseract is not installed, so names cannot be read: the accounts are called account1, account2... \
              Rename them on the Accounts page. Changing between them works the same");
    }
    let mut known: Vec<(String, Img)> = list.iter()
        .filter_map(|(n, _)| Some((n.clone(), gray(&Img::load(&paths::data("profiles").join(n).join("profile.png"))?)))).collect();
    say!("[PROFILES] Looking for up to {target} accounts, {} are known", list.len());
    open_list(b)?;
    b.wait(2.0)?;
    let (mut open, mut page, mut empty, mut kept_picture) = (false, SCROLL_DOWN, 0, false);
    let most = 6 + target + target / 2;
    let mut looks = 0;
    while list.len() < target && looks < most {
        looks += 1;
        let (f, shown) = look(b, open)?;
        if !shown {
            say!("[PROFILES] The account list is not on the screen");
            if !ask("Open the list of accounts (Settings, Supercell ID), then click Continue.", &[])? {
                break;
            }
            continue;
        }
        open = true;
        let mut same = 0;
        let (found, refused) = read_list(b, &f, words, |new| {
            let twin = known.iter().find(|k| alike(&gray(new), &k.1) >= 0.98);
            same += twin.is_some() as usize;
            twin.is_some()
        });
        let mut new = 0;
        for a in found.into_iter().take(target - list.len()) {
            let picture = gray(&a.picture);
            if known.iter().any(|k| alike(&picture, &k.1) >= 0.98) {
                continue;
            }
            let name = free_name(&a.name, words, &list);
            paths::write_whole(&paths::data("profiles").join(&name).join("profile.png"), &a.picture.png())?;
            say!("[PROFILES] Saved {name}");
            known.push((name.clone(), picture));
            list.push((name, true));
            save_list(&list)?;
            new += 1;
        }
        if new == 0 && refused > 0 && same == 0 && !kept_picture {
            kept_picture = true;
            say!("[PROFILES] {refused} cards found, but no account");
            b.save_picture(&f, "profile_calibration");
        }
        if list.len() >= target {
            break;
        }
        if new > 0 || empty < 2 {
            empty = if new > 0 { 0 } else { empty + 1 };
            b.swipe(page)?;
            b.wait(1.2)?;
        } else if page == SCROLL_DOWN {
            // the end of the list, and accounts are missing: one can sit between two pages
            say!("[PROFILES] {} of {target} accounts so far, going through the list again in smaller steps", list.len());
            for _ in 0..2 + target / 3 {
                b.swipe(SCROLL_UP)?;
                b.wait(0.6)?;
            }
            b.wait(1.0)?;
            (page, empty) = (SCROLL_HALF, 0);
        } else {
            empty = 0;
            let text = "{0} of {1} accounts found. Scroll to the missing ones, then click Continue.";
            if looks < most && !ask(text, &[list.len().to_string(), target.to_string()])? {
                break;
            }
        }
    }
    if list.len() < target {
        say!("[PROFILES] Found {} of {target} accounts after {looks} looks", list.len());
        b.save_picture(&b.grab_plain()?, "profile_calibration");
    }
    save_list(&list)?;
    for (name, _) in &list {
        config::load(Some(name)); // gives a new account its settings
    }
    close_list(b)?;
    b.tap_away()?;
    match b.wait_until(30.0, 1.0, |b, f| Ok(b.vision.is_home(f).then_some(())))? {
        Some(()) => Ok(list.len()),
        None => lost("The village did not come back after looking for accounts"),
    }
}

/// Close what opened over the village just after it loaded: such a window would take the taps that open the list.
fn clear_village(b: &Bot) -> Res<()> {
    actions::close_popups(b, 3)?;
    b.wait_until(10.0, 1.0, |b, f| Ok(b.vision.is_home(f).then_some(())))?;
    Ok(())
}

/// Open the list, in a second try after closing everything.
fn opened(b: &Bot) -> Res<Option<Frame>> {
    for _ in 0..2 {
        clear_village(b)?;
        open_list(b)?;
        let end = b.now() + 15.0;
        while b.now() < end {
            let (f, shown) = look(b, false)?;
            if shown {
                return Ok(Some(f));
            }
            b.wait(0.25)?;
        }
        say!("[PROFILES] The account list did not open, closing windows and trying again");
        b.save_picture(&b.grab_plain()?, "profile_list_missing");
        close_list(b)?;
    }
    Ok(None)
}

/// Play another account. True when its village is on the screen: then call `b.set_account`. False when the account was
/// not found or did not load: then a recovery is needed.
pub fn switch(b: &Bot, name: &str, tapped: &mut dyn FnMut()) -> Res<bool> {
    let Some(picture) = Img::load(&paths::data("profiles").join(name).join("profile.png")).map(|i| gray(&i)) else {
        say!("[PROFILES] {name} has no saved picture: look for the accounts again");
        return Ok(false);
    };
    let limit = config::load(Some(name)).num("PROFILE_MATCH_THRESHOLD") as f32;
    let steps = (calibrated().max(1) * 2).div_ceil(5);
    // the second time in half pages: an account can sit between two pages of a long list
    'tries: for (page, steps_down) in [(SCROLL_DOWN, steps), (SCROLL_HALF, steps * 2 + 1)] {
        let Some(mut f) = opened(b)? else {
            say!("[PROFILES] The account list did not open");
            return Ok(false);
        };
        for step in 0..steps_down {
            if step > 0 {
                f = look(b, true)?.0;
            }
            if let Some(at) = f.best(&picture, f.whole()).filter(|h| h.score >= limit) {
                say!("[PROFILES] {name} found, tapping");
                b.tap(at.centre())?;
                tapped();
                b.wait(3.0)?;
                if loaded(b)? {
                    say!("[PROFILES] {name} is loaded");
                    return Ok(true);
                }
                say!("[PROFILES] The village of {name} did not show after the tap");
                continue 'tries;
            }
            b.swipe(page)?;
            b.wait(1.0)?;
        }
        say!("[PROFILES] Going back to the top of the list");
        for _ in 0..steps {
            b.swipe(SCROLL_UP)?;
            b.wait(1.0)?;
        }
        // the taps that open the list again must not land on it
        close_list(b)?;
    }
    say!("[PROFILES] {name} was not found on the account list");
    Ok(false)
}

/// Another village takes 15 to 25 seconds and may open with a window of its own.
fn loaded(b: &Bot) -> Res<bool> {
    let end = b.now() + 60.0;
    while b.now() < end {
        if b.is_home()? {
            return Ok(true);
        }
        actions::close_popups(b, 3)?;
        b.wait(1.5)?;
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_folders() {
        assert_eq!(clean_name("  Chief  Bob!! 7\n"), "chief_bob_7");
        assert_eq!(clean_name("日本"), "");
    }

    #[test]
    fn the_first_line_ends_at_a_gap() {
        assert_eq!(first_line(&[0, 9, 9, 0, 0, 9, 1, 0, 0, 0, 0, 9]), Some((1, 5)));
        assert_eq!(first_line(&[0, 0]), None);
        assert_eq!(first_line(&[]), None);
    }
}
