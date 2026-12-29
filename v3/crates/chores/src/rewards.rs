//! Claim free rewards in the Events window. Event pages all look different, so only the Claim buttons of the list are used.
use crate::look::deselect;
use core3::{say, Area, Bot, Frame, Pt, Res};

const EVERY: f64 = 3.0 * 3600.0;
const EVENTS: Pt = (395, 838);
const CLOSE: Pt = (1318, 66);
const CROSS: Area = (1300, 20, 1460, 120);

pub fn due(b: &Bot) -> bool {
    b.cfg().on("CLAIM_EVENT_REWARDS") && b.due("rewards")
}

fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "events_title", 0.8, (650, 30, 950, 105)).is_some()
}

/// The list of events, opened when it is not on the screen.
fn events(b: &Bot) -> Res<Option<Frame>> {
    let f = b.grab()?;
    if is_open(b, &f) {
        return Ok(Some(f));
    }
    b.tap(EVENTS)?;
    b.wait(2.0)?;
    Ok(Some(b.grab()?).filter(|f| is_open(b, f)))
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("rewards", EVERY);
    let Some(mut list) = events(b)? else {
        say!("[REWARDS] Events window did not open");
        return deselect(b, 0.3);
    };
    let mut claimed: Vec<Pt> = vec![];
    while claimed.len() < 5 {
        // a Claim that is still there after a visit has nothing more to give
        let new = |p: &Pt| claimed.iter().all(|c| (c.0 - p.0).abs() >= 30 || (c.1 - p.1).abs() >= 30);
        let Some(at) = b.vision.find(&list, "events_claim", 0.82, None).filter(new) else { break };
        claimed.push(at);
        b.tap(at)?;
        b.wait(2.0)?;
        // it opens the page of the event
        if let Some(x) = b.find("upgrade_window_close", 0.8, CROSS)? {
            b.tap(x)?;
            b.wait(1.5)?;
        }
        match events(b)? {
            Some(f) => list = f,
            None => break,
        }
    }
    if !claimed.is_empty() {
        say!("[REWARDS] Claimed rewards from {} event(s)", claimed.len());
    }
    for _ in 0..2 {
        if !is_open(b, &b.grab()?) {
            break;
        }
        b.tap(CLOSE)?;
        b.wait(1.0)?;
    }
    Ok(())
}
