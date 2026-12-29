//! The tour the game gives on its first start: tap through it.
use core3::{points as p, say, Bot, Res};

/// True when the tour was there and has been worked through.
pub fn run(b: &Bot) -> Res<bool> {
    if b.find("new_ui", p::NEW_UI_MATCH_THRESHOLD, None)?.is_none() {
        return Ok(false);
    }
    say!("[NEW_UI] New UI intro detected, running walkthrough");
    for (ms, at) in p::NEW_UI_INTRO_STEPS {
        b.wait(ms as f64 / 1000.0)?;
        match *at {
            [x, y] => b.tap_exact((x, y))?,
            [x, y, ms] => b.hold((x, y), ms)?,
            [x1, y1, x2, y2, ms] => b.swipe((x1, y1, x2, y2, ms))?,
            _ => {}
        }
    }
    say!("[NEW_UI] New UI intro complete");
    b.wait(2.0)?;
    Ok(true)
}
