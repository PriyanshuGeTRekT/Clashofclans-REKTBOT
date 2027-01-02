//! Small things many parts of the bot do.
use crate::{points as p, say, zoom, Area, Bot, EndButton, Frame, Pt, Res};
use imgproc::hsv;

pub fn is_menu_open(f: &Frame) -> bool {
    let c = f.crop(p::HOME_MENU_OPEN_CHECK_REGION);
    let red = c.d.chunks_exact(3).filter(|p| p[2] > 170 && p[1] < 90 && p[0] < 90).count();
    !c.is_empty() && red as f32 / (c.w * c.h) as f32 >= p::HOME_MENU_OPEN_MIN_RED_FRACTION
}

pub fn close_menu(b: &Bot) -> Res<()> {
    if is_menu_open(&b.grab()?) {
        b.tap(p::HOME_MENU_CLOSE)?;
        b.wait(0.5)?;
    }
    Ok(())
}

pub fn close_menu_and_reset(b: &Bot) -> Res<()> {
    close_menu(b)?;
    zoom::out_home(b)?;
    b.wait(0.3)?;
    b.tap_away()?;
    b.wait(0.4)
}

/// Close the Star Bonus after a battle; other windows over the village too.
pub fn close_star_bonus(b: &Bot, seconds: f64) -> Res<bool> {
    if b.wait_for("home_star_bonus", 0.85, None, seconds, 0.5)?.is_some() {
        say!("[HOME] Star bonus received, tapping Okay");
        b.tap(p::HOME_STAR_BONUS_OKAY)?;
        b.wait(1.0)?;
        close_popups(b, 3)?;
        return Ok(true);
    }
    Ok(close_popups(b, 3)?.is_some())
}

/// Tap Return Home where it is; the end screen moves it now and then.
pub fn return_home(b: &Bot) -> Res<bool> {
    let f = b.grab()?;
    let at = b.vision.end_button(&f).map(|e| e.1).or_else(|| b.vision.find(&f, "return_home", 0.8, (300, 560, 1300, 900)));
    b.tap(at.unwrap_or(p::BATTLE_RETURN_HOME_BUTTON))?;
    Ok(at.is_some())
}

/// "Welcome Back Chief!" has only an Okay. It is known by its title, so this is never the Okay of a question.
pub fn close_welcome_back(b: &Bot, f: &Frame) -> Res<bool> {
    if b.vision.find(f, "welcome_back", 0.8, (300, 40, 1300, 190)).is_none() {
        return Ok(false);
    }
    say!("[HOME] Welcome Back window, tapping Okay");
    b.tap(b.vision.find(f, "welcome_back_okay", 0.8, (500, 600, 1100, 880)).unwrap_or((818, 750)))?;
    b.wait(1.0)?;
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Closed {
    Okay,
    Cross,
}

/// Close windows over the village by their red X. A green Okay is never tapped: it can spend gems.
pub fn close_popups(b: &Bot, rounds: usize) -> Res<Option<Closed>> {
    let mut done = None;
    for _ in 0..rounds {
        let f = b.grab()?;
        if close_welcome_back(b, &f)? {
            done = Some(Closed::Okay);
        } else if let Some(at) = b.vision.store_window(&f) {
            say!("[HOME] Message of the Supercell Store over the village, closing it");
            b.tap(at)?;
            done = Some(Closed::Cross);
            b.wait(1.0)?;
        } else if let Some(at) = b.vision.find(&f, "upgrade_window_close", 0.6, (900, 0, 1600, 320)) {
            say!("[HOME] Window over the village, tapping its close X");
            b.tap(at)?;
            done = Some(Closed::Cross);
            b.wait(1.0)?;
        } else {
            break;
        }
    }
    Ok(done)
}

const REWARD_TEXT: Area = (450, 540, 1150, 880);

/// The green Continue of a reward: the whole button, else its lettering at any size.
pub fn continue_button(b: &Bot, f: &Frame) -> Option<Pt> {
    let v = &b.vision;
    v.find_scaled(f, "snack_continue", REWARD_TEXT, 0.8, &[1.0, 0.95, 1.05, 0.9, 1.1])
        .or_else(|| v.find_scaled(f, "chest_continue", p::CHEST_CONTINUE_SEARCH_REGION, 0.8, &[1.0, 0.97, 0.94, 0.9, 1.04, 1.08]))
        .or_else(|| v.find_scaled(f, "card_continue", REWARD_TEXT, 0.8, &[1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8]))
}

/// The Snack Pack lies on a wooden table that fills the screen.
pub fn is_snack_table(f: &Frame) -> bool {
    let (w, h) = (f.w as f64, f.h as f64);
    let c = hsv(&f.crop(((w * 0.1) as i32, (h * 0.5) as i32, (w * 0.9) as i32, (h * 0.8) as i32)));
    let wood = c.d.chunks_exact(3).filter(|p| (6..=24).contains(&p[0]) && p[1] >= 90 && p[2] >= 70).count();
    !c.is_empty() && wood as f64 / (c.w * c.h) as f64 >= 0.68
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reward {
    Continued,
    Hit,
}

/// Work through a reward scene (Snack Pack, chest). `open` also taps the pack to open it.
pub fn reward_scene(b: &Bot, open: bool) -> Res<Option<Reward>> {
    let (mut done, mut quiet) = (None, 0);
    let end = b.now() + 30.0;
    while b.now() < end && quiet < 6 {
        let f = b.grab()?;
        if let Some(at) = continue_button(b, &f) {
            say!("[HOME] Reward screen, tapping Continue");
            b.tap(at)?;
            b.wait(0.8)?;
            (done, quiet) = (Some(Reward::Continued), 0);
            continue;
        }
        if !open || b.vision.is_home(&f) {
            break;
        }
        if !is_snack_table(&f) || !b.vision.no_home_buttons(&f) || b.vision.is_battle(&f) || b.vision.is_battle_end(&f) {
            if done.is_none() {
                break;
            }
            quiet += 1; // between two rewards the screen flashes
            b.wait(0.4)?;
            continue;
        }
        if done != Some(Reward::Hit) {
            say!("[HOME] Snack Pack screen, tapping the pack to open it");
        }
        for _ in 0..4 {
            b.tap_in((730, 400, 870, 500))?;
            b.wait_between(0.18, 0.3)?;
        }
        quiet += (done == Some(Reward::Continued)) as i32;
        done = done.or(Some(Reward::Hit));
        b.wait(0.5)?;
    }
    Ok(done)
}

/// Claim a card after a battle: it has to be tapped open, sometimes more than once, then it has a Continue. The next
/// card can follow at once, and at the end the village is there or the way to it. True when it was seen to the end.
pub fn open_card(b: &Bot) -> Res<bool> {
    let end = b.now() + 45.0;
    let (mut unknown, mut cards) = (None, 0);
    while b.now() < end {
        let f = b.grab()?;
        let v = &b.vision;
        if v.is_home(&f) {
            return Ok(true);
        }
        if let Some((kind, at)) = v.end_button(&f) {
            say!("[CARD] {}", if kind == EndButton::Home { "Done, returning home" } else { "Claiming the reward" });
            b.tap(at)?;
            b.wait(1.5)?;
            if kind == EndButton::Home {
                return Ok(true);
            }
        } else if let Some(at) = continue_button(b, &f) {
            cards += 1;
            say!("[CARD] Card {cards} received, continuing");
            b.tap(at)?;
            b.wait(1.2)?;
        } else if let Some(at) = v.find(&f, "card_screen", 0.8, None) {
            for _ in 0..3 {
                b.tap(at)?;
                b.wait(0.35)?;
            }
        } else {
            // a card of another look, or something in between: wait, then tap the middle, but never on the village
            let since = *unknown.get_or_insert(b.now());
            if b.now() - since > 2.5 && v.no_home_buttons(&f) && !v.is_battle(&f) {
                b.tap_in((740, 400, 860, 480))?;
            }
            b.wait(0.5)?;
            continue;
        }
        unknown = None;
    }
    say!("[CARD] The reward was not finished in time");
    Ok(false)
}

/// Open a treasure chest: tap until Continue shows, keep a picture of what was in it.
pub fn open_chest(b: &Bot) -> Res<()> {
    b.wait(1.0)?;
    let end = b.now() + 20.0;
    let mut at = None;
    while at.is_none() && b.now() < end {
        for _ in 0..3 {
            b.tap_in((600, 350, 1000, 650))?;
            b.wait(0.1)?;
        }
        at = b.vision.find_scaled(&b.grab()?, "chest_continue", p::CHEST_CONTINUE_SEARCH_REGION, p::CHEST_CONTINUE_MATCH_THRESHOLD, &[1.0, 0.97]);
    }
    let path = crate::paths::data("treasureloot").join(chrono::Local::now().format("treasure_%Y-%m-%d_%H-%M-%S.png").to_string());
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let _ = b.grab()?.save(&path);
    b.tap(at.unwrap_or(p::EVENT_CHEST_CONTINUE_BUTTON))?;
    b.wait(1.0)
}

pub fn scroll_down(b: &Bot) -> Res<()> {
    b.swipe((815, 550, 813, 0, 150))
}

pub fn scroll_up(b: &Bot) -> Res<()> {
    b.swipe((813, 295, 815, 576, 600))
}
