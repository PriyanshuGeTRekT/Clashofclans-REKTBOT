//! Ranked Battle: the card next to "Find a Match" in the battle menu. Signing up and attacking are off unless the user
//! switched them on.
use crate::battle;
use crate::war::{load, strategy};
use core3::{points, say, Area, Bot, Frame, Res, Vision};
use imgproc::{outer_boxes, scale, threshold, Img, Interp};

const CARD: Area = (500, 590, 920, 780);
const COUNTER: Area = (660, 670, 800, 720);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// the menu changed: open it again
    SignedUp,
    /// the menu is still open: call `run_match` next
    Match,
}

/// Attacks per day; the day as days since year 1.
#[derive(Default)]
struct Today {
    day: i32,
    attacks: i64,
}

fn today<R>(b: &Bot, use_it: impl FnOnce(&mut i64) -> R) -> R {
    use chrono::{Datelike, Local, TimeZone};
    let day = Local.timestamp_opt(b.now() as i64, 0).earliest().map_or(0, |t| t.num_days_from_ce());
    b.kept_own::<Today, _>(|t| {
        if t.day != day {
            *t = Today { day, attacks: 0 };
        }
        use_it(&mut t.attacks)
    })
}

/// The saved army for ranked battles, None for the same as for farming. With "Current Army" for farming nothing is
/// switched: that army could not be put back afterwards.
pub fn army_slot(b: &Bot) -> Option<i64> {
    let c = b.cfg();
    if c.int("SELECTED_ARMY_SLOT") == 8 {
        return None;
    }
    c.text("RANKED_ARMY_SLOT").trim().parse().ok()
}

/// (used, all) of "3/14". The last two signs are the total, the one before them is the stroke.
pub fn counter(v: &Vision, f: &Frame) -> Option<(i64, i64)> {
    let c = f.crop(COUNTER);
    let cream = c.d.chunks_exact(3).map(|p| if p[0] > 130 && p[1] > 215 && p[2] > 215 { 255 } else { 0 }).collect();
    let mask = threshold(&scale(&Img { w: c.w, h: c.h, c: 1, d: cream }, 2.0, 2.0, Interp::Linear), 128, 255, 0);
    let mut boxes = outer_boxes(&mask);
    boxes.retain(|b| b.h > 14);
    boxes.sort_by_key(|b| b.x);
    let signs: Vec<char> = boxes.iter().map(|b| v.digit_ui(&mask.crop_rect(*b).border(4, 0)).unwrap_or('?')).collect();
    if signs.len() < 4 {
        return None;
    }
    let number = |s: &[char]| s.iter().collect::<String>().parse::<i64>().ok();
    let (used, all) = (number(&signs[..signs.len() - 3])?, number(&signs[signs.len() - 2..])?);
    (used <= all).then_some((used, all))
}

/// With the battle menu open: sign up when that is wanted, or tell that a ranked attack is there and wanted.
pub fn battle_menu(b: &Bot) -> Res<Option<Action>> {
    let c = b.cfg();
    if !c.on("RANKED_AUTO_SIGNUP") && !c.on("RANKED_ATTACKS_ENABLED") {
        return Ok(None);
    }
    let f = b.grab()?;
    let v = &b.vision;
    let sign_up = v.find(&f, "ranked_signup", 0.85, CARD).or_else(|| v.find(&f, "ranked_join_tournament", 0.85, CARD));
    if let Some(at) = sign_up {
        if !c.on("RANKED_AUTO_SIGNUP") || !b.due("ranked_signed_up") {
            return Ok(None);
        }
        say!("[RANKED] Signing up for the upcoming Ranked Battle tournament");
        b.tap(at)?;
        b.wait(1.5)?;
        let f = b.grab()?;
        if v.find(&f, "ranked_signup_dialog_title", 0.8, (380, 90, 1220, 180)).is_none() {
            say!("[RANKED] Sign-up dialog did not open");
        } else if let Some(at) = v.find(&f, "ranked_signup_confirm", 0.8, (880, 640, 1300, 780)) {
            b.tap(at)?;
            b.wait(1.5)?;
            // the button can stay for a moment; the next tournament is another matter
            b.later("ranked_signed_up", 3600.0);
            say!("[RANKED] Signed up");
        }
        return Ok(Some(Action::SignedUp));
    }
    if v.find(&f, "ranked_find_match_btn", 0.8, CARD).is_some() {
        if !c.on("RANKED_ATTACKS_ENABLED") || !b.due("ranked_again") {
            return Ok(None);
        }
        if b.cant_zoom() {
            say!("[RANKED] The bot can't zoom out right now, so no ranked attack is used up");
            return Ok(None);
        }
        let Some((used, all)) = counter(v, &f) else {
            say!("[RANKED] Could not read the ranked attack counter");
            return Ok(None);
        };
        let most = match c.int("RANKED_MAX_PER_DAY") { n if n > 0 => n, _ => 14 };
        if used >= all || today(b, |n| *n) >= most {
            return Ok(None);
        }
        say!("[RANKED] Ranked attacks used {used}/{all}: attacking");
        return Ok(Some(Action::Match));
    }
    if v.find(&f, "ranked_title", 0.8, (500, 520, 920, 620)).is_some() && b.due("ranked_picture") {
        b.later("ranked_picture", 3600.0);
        say!("[RANKED] The ranked card shows something that is not known yet");
        b.save_picture(&f, "ranked_state");
    }
    Ok(None)
}

/// Something did not open: farm for a while before the next try.
pub fn not_now(b: &Bot) {
    b.later("ranked_again", 900.0);
}

/// Play one ranked attack from the open battle menu. False when nothing was spent.
pub fn run_match(b: &Bot) -> Res<bool> {
    if !b.cfg().on("RANKED_ATTACKS_ENABLED") {
        return Ok(false);
    }
    let Some(at) = b.find("ranked_find_match_btn", 0.8, CARD)? else { return Ok(false) };
    b.tap(at)?;
    if b.wait_for("ranked_army_title", 0.8, (20, 140, 300, 195), 8.0, 1.0)?.is_none() {
        say!("[RANKED] Ranked army overview did not open");
        return Ok(false);
    }
    let Some(at) = b.find("ranked_army_attack", 0.8, (1250, 750, 1580, 850))? else {
        say!("[RANKED] Attack! button not found in the army overview");
        b.tap(points::HOME_ARMY_TAB_CLOSE)?;
        return Ok(false);
    };
    b.tap(at)?;
    if b.wait_for("ranked_confirm_title", 0.8, (580, 195, 1020, 270), 5.0, 1.0)?.is_some() {
        if let Some(at) = b.find("ranked_confirm_attack", 0.8, (820, 540, 1090, 650))? {
            b.tap(at)?;
        }
    }
    load(b, 60.0, "the ranked battle did not load")?;
    today(b, |n| *n += 1);
    let strategy = strategy(b, "RANKED_ATTACK_STRATEGY");
    say!("[RANKED] Attacking with {strategy}");
    if let Some(r) = battle(b, "ranked", &strategy, [0; 3])? {
        say!("[RANKED] Ranked attack finished: {} star(s)", r.stars);
    }
    match b.wait_until(15.0, 1.0, |b, f| Ok(b.vision.is_home(f).then_some(())))? {
        Some(()) => Ok(true),
        None => core3::lost("the village did not come back after the ranked battle"),
    }
}
