//! Error windows of the game, and getting back to the village when the bot lost its way.
use crate::{actions, points as p, say, Bot, Frame, Halt, Res};
use std::sync::atomic::Ordering::SeqCst;

/// Deal with an error window. True when one was closed and the bot can go on where it was;
/// Err(Restarted) when the game had to be loaded again.
pub fn handle_error_window(b: &Bot, f: &Frame) -> Res<bool> {
    let area = p::ERROR_POPUP_CHECK_REGION;
    let Some((name, mut button, reload)) = b.vision.error_window(f, 0.8, area) else { return Ok(false) };
    if name == "error_device" {
        // somebody plays this village on another device: leave it to them for a while
        let minutes = b.cfg().num("DEVICE_CONFLICT_WAIT_MINUTES").max(0.0);
        if minutes > 0.0 {
            say!("[ERROR] Another device is connecting to this village. Reconnecting in {minutes} minute(s)");
            let until = b.now() + minutes * 60.0;
            b.ctl.set_hold(until);
            b.ctl.conflict.store(true, SeqCst);
            let mut over = Ok(());
            while over.is_ok() && b.now() < until && b.ctl.hold() > 0.0 {
                over = b.wait(0.5);
            }
            b.ctl.conflict.store(false, SeqCst);
            over?;
            b.ctl.set_hold(0.0);
            match b.vision.error_window(&b.grab_plain()?, 0.8, area) {
                Some((_, at, _)) => button = at,
                None => {
                    say!("[ERROR] The wait is over and the window is gone, carrying on");
                    return Err(Halt::Restarted);
                }
            }
            say!("[ERROR] The wait is over, reconnecting to the village");
        }
    }
    b.tap(button)?;
    say!("[ERROR] Closed a window of the game: {name}");
    if !reload {
        b.wait(0.5)?;
        return Ok(true);
    }
    // the game often comes back by itself
    let end = b.now() + 60.0;
    while b.now() < end {
        b.wait(3.0)?;
        let f = b.grab_plain()?;
        if b.vision.is_home(&f) || b.vision.is_battle(&f) || b.vision.is_builder_base(&f) {
            say!("[ERROR] The game is back");
            return Err(Halt::Restarted);
        }
        if let Some((_, at, _)) = b.vision.error_window(&f, 0.8, area) {
            b.tap(at)?;
        }
    }
    say!("[ERROR] The game did not come back by itself, restarting it");
    restart_game(b)?;
    Err(Halt::Restarted)
}

pub fn restart_game(b: &Bot) -> Res<()> {
    b.close_game();
    b.wait(2.0)?;
    b.start_game();
    b.wait(10.0)
}

/// Get back to the village. `asked`: the user pressed "Run recovery", so nothing is waited for.
pub fn run(b: &Bot, asked: bool) -> Res<()> {
    say!("[RECOVERY] Running recovery");
    b.pause_point()?;
    let f = b.grab_plain()?;
    if asked && b.vision.is_home(&f) {
        say!("[RECOVERY] The village is on the screen, starting a new round");
        return Ok(());
    }
    if let Some((name, at, _)) = b.vision.error_window(&f, 0.85, f.whole()) {
        if name != "error_device" || asked {
            b.tap(at)?;
            return b.wait(8.0);
        }
        return match handle_error_window(b, &f) {
            Err(Halt::Restarted) | Ok(_) => Ok(()),
            Err(e) => Err(e),
        };
    }
    if b.brain().rescue(b)? {
        return Ok(());
    }
    restart_game(b)?;
    say!("[RECOVERY] Relaunched");
    Ok(())
}

/// Wait for the village, closing what opens over it. False when it did not show in time.
pub fn wait_for_home(b: &Bot, seconds: f64) -> Res<bool> {
    let end = b.now() + seconds;
    while b.now() < end {
        b.pause_point()?;
        if b.is_home()? {
            return Ok(true);
        }
        actions::close_popups(b, 1)?;
        b.wait(2.0)?;
    }
    Ok(false)
}
