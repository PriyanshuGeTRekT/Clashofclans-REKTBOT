//! What the game shows between its start and the village.
use crate::intro;
use core3::{actions, say, Bot, Frame, Pt, Res};

/// Deal with a window or scene that stands before the village. Its name when there was one: look at the screen again then.
/// For "maintenance_break" nothing can be done but wait.
pub fn check(b: &Bot, f: &Frame) -> Res<Option<&'static str>> {
    let sees = |key: &str| b.vision.find(f, key, 0.85, None);
    if sees("maintenance_break").is_some() {
        say!("[MAIN] Maintenance break detected");
        return Ok(Some("maintenance_break"));
    }
    if actions::close_welcome_back(b, f)? {
        return Ok(Some("welcome_back"));
    }
    if sees("event_dialog").is_some() {
        return event_dialog(b).map(Some);
    }
    if sees("piggy_bank").is_some() {
        say!("[MAIN] Piggy bank detected, tapping through");
        taps(b, (800, 813), 4)?;
        return Ok(Some("piggy_bank"));
    }
    if let Some(at) = sees("card_screen") {
        say!("[MAIN] Card detected, tapping through");
        taps(b, at, 3)?;
        b.wait(2.0)?;
        card_continue(b)?;
        return Ok(Some("card_open"));
    }
    if sees("treasure_chest").is_some() {
        say!("[TREASURE] Chest detected, opening");
        actions::open_chest(b)?;
        return Ok(Some("treasure_chest"));
    }
    if b.vision.find(f, "claim_daily", 0.85, (1180, 620, 1430, 760)).is_some() {
        say!("[MAIN] Return bonus detected, claiming daily reward");
        for (at, seconds) in [((224, 333), 0.8), ((1304, 701), 0.6), ((1346, 129), 0.8)] {
            b.tap(at)?;
            b.wait(seconds)?;
        }
        return Ok(Some("return_bonus"));
    }
    Ok(None)
}

fn taps(b: &Bot, at: Pt, times: usize) -> Res<()> {
    for _ in 0..times {
        b.tap(at)?;
        b.wait(0.4)?;
    }
    Ok(())
}

fn event_dialog(b: &Bot) -> Res<&'static str> {
    if intro::run(b)? {
        return Ok("new_ui");
    }
    say!("[MAIN] Event dialog detected, dismissing");
    for _ in 0..10 {
        b.tap_away()?;
        b.wait(0.5)?;
        if intro::run(b)? {
            return Ok("new_ui");
        }
    }
    card_continue(b)?;
    Ok("event_dialog")
}

fn card_continue(b: &Bot) -> Res<()> {
    if let Some(at) = b.find("card_continue", 0.85, None)? {
        say!("[MAIN] Card detected, continuing");
        b.tap(at)?;
        b.wait(0.5)?;
    }
    Ok(())
}

/// Somebody attacks the village: the game lets nobody in until that is over.
pub fn wait_for_attack_to_end(b: &Bot) -> Res<()> {
    let attacked = || -> Res<bool> { Ok(b.find("village_under_attack", 0.85, None)?.is_some()) };
    if !attacked()? {
        return Ok(());
    }
    say!("[MAIN] Village under attack, waiting until finish");
    let end = b.now() + 180.0;
    while b.now() < end {
        b.wait(5.0)?;
        if !attacked()? {
            break;
        }
    }
    Ok(())
}
