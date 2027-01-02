//! The Clan Capital: raid attacks on raid weekends, and Capital Gold for the Capital Treasury. Both are off unless
//! their setting is on.
use crate::{keep_picture, no_extras, raid, share, shore};
use core3::{lost, say, Area, Bot, Frame, Pt, Res};

const RAIDS: &str = "capital_raids";
const GIVE: &str = "capital_give";
const LOOK_AGAIN: f64 = 4.0 * 3600.0;
/// Something went wrong: try again soon, but only a few times in a row.
const RETRY: f64 = 600.0;
const MOST_FAILS: u32 = 3;

const RAID_MAP_BUTTON: Pt = (1495, 815);
/// The number on the red tag above "Raid Info", without the sword beside it: that one moves and sparkles.
const ATTACKS_LEFT: Area = (1430, 655, 1540, 730);
/// The "i" beside the title: a list of the upgrades that are open.
const INFO: Pt = (680, 33);
const INFO_LIST: Area = (590, 110, 1010, 600);
const TREASURY_BUTTON: Area = (560, 690, 1300, 860);
const TREASURY_TITLE: Area = (560, 15, 1040, 95);
const TREASURY_CLOSE: Pt = (1313, 50);
const CONTRIBUTE: Area = (1040, 730, 1340, 860);
const GOLD: Area = (1390, 30, 1510, 72);
const MAP_BUTTON: Pt = (105, 800);

#[derive(Default)]
struct Own {
    raid_fails: u32,
    give_fails: u32,
    told: bool,
}

pub fn due(b: &Bot) -> bool {
    let c = b.cfg();
    c.on("CAPITAL_RAIDS_ENABLED") && !no_extras(&c) && b.due(RAIDS)
}

pub fn contribute_due(b: &Bot) -> bool {
    let c = b.cfg();
    c.on("CAPITAL_CONTRIBUTE") && !no_extras(&c) && b.due(GIVE)
}

/// After a failure: soon again, or after the usual time when it keeps failing.
fn failed(b: &Bot, timer: &str, count: fn(&mut Own) -> &mut u32) {
    let give_up = b.kept_own(|o: &mut Own| {
        let n = count(o);
        *n = if *n + 1 >= MOST_FAILS { 0 } else { *n + 1 };
        *n == 0
    });
    if give_up {
        say!("[CAPITAL] Giving up for {} hours", LOOK_AGAIN / 3600.0);
    } else {
        say!("[CAPITAL] Trying again in {} minutes", RETRY / 60.0);
    }
    b.later(timer, if give_up { LOOK_AGAIN } else { RETRY });
}

fn must_be_home(home: bool) -> Res<()> {
    if home { Ok(()) } else { lost("the way back from the Clan Capital was not found") }
}

/// A zero on the map is proof that no raid attack is left. Other numbers reach 0.67 at most.
pub fn none_left(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "capital_attacks_zero", 0.9, ATTACKS_LEFT).is_some()
}

/// The clan finished a raid: a window with "Next Raid" covers the map.
fn next_raid(b: &Bot) -> Res<()> {
    if let Some(at) = shore::next_raid(b, &b.grab()?) {
        say!("[CAPITAL] Raid finished by the clan, moving on to the next raid");
        b.tap(at)?;
        b.wait(3.0)?;
    }
    Ok(())
}

/// Use the raid attacks that are left this weekend.
pub fn run(b: &Bot) -> Res<()> {
    if !due(b) {
        return Ok(());
    }
    let c = b.cfg();
    if !c.on("CAPITAL_CONTRIBUTE") && !b.kept_own(|o: &mut Own| std::mem::replace(&mut o.told, true)) {
        say!("[CAPITAL] Raids only: \"Give Capital Gold to the Capital Treasury\" is off for this account");
    }
    // an error window in the middle must not cost the weekend
    b.later(RAIDS, RETRY);
    if !shore::fly(b)? {
        failed(b, RAIDS, |o| &mut o.raid_fails);
        return must_be_home(b.is_home()?);
    }
    // its window covers the button of the raid map, and leads there too
    next_raid(b)?;
    if !shore::on_raid_map(b, &b.grab()?) {
        b.tap(RAID_MAP_BUTTON)?;
        b.wait(2.0)?;
        next_raid(b)?;
    }
    if !shore::wait_screen(b, 10.0, shore::on_raid_map)? {
        say!("[CAPITAL] No raid weekend running (Raid Map did not open)");
        b.later(RAIDS, LOOK_AGAIN);
        return must_be_home(shore::go_home(b)?);
    }
    let most = match c.int("CAPITAL_MAX_RAIDS") {
        0 => 6,
        n => n,
    };
    let mut attacks = 0;
    while attacks < most {
        b.pause_point()?;
        next_raid(b)?;
        // a button that is not found proves nothing, so the number is read again then: after a battle it can come late
        let mut none = none_left(b, &b.grab()?);
        let chosen = !none && raid::choose_district(b)?;
        none = none || !chosen && none_left(b, &b.grab()?);
        if none {
            say!("[CAPITAL] No raid attacks left (zero counter recognised)");
            break;
        }
        if !chosen {
            say!("[CAPITAL] No enabled district Attack button recognised; availability is unknown");
            keep_picture(b, "capital_district_not_recognised")?;
        }
        if !chosen || !raid::battle(b)? {
            failed(b, RAIDS, |o| &mut o.raid_fails);
            return must_be_home(shore::go_home(b)?);
        }
        attacks += 1;
    }
    b.kept_own(|o: &mut Own| o.raid_fails = 0);
    b.later(RAIDS, LOOK_AGAIN);
    say!("[CAPITAL] {attacks} raid attack(s) made");
    must_be_home(shore::go_home(b)?)
}

/// Put all Capital Gold into the Capital Treasury.
pub fn contribute(b: &Bot) -> Res<()> {
    if !contribute_due(b) {
        return Ok(());
    }
    b.later(GIVE, RETRY);
    if !shore::fly(b)? {
        failed(b, GIVE, |o| &mut o.give_fails);
        return must_be_home(b.is_home()?);
    }
    b.wait(1.5)?;
    shore::close_next_raid(b)?;
    let result = give(b)?;
    say!("[CAPITAL] Treasury: {result}");
    b.kept_own(|o: &mut Own| o.give_fails = 0);
    b.later(GIVE, LOOK_AGAIN);
    // from Capital Peak back to the map of the Clan Capital
    for _ in 0..3 {
        let f = b.grab()?;
        if shore::on_capital(b, &f) {
            break;
        }
        close_treasury(b)?;
        b.tap(MAP_BUTTON)?;
        shore::wait_screen(b, 6.0, shore::on_capital)?;
    }
    must_be_home(shore::go_home(b)?)
}

/// On the map of the Clan Capital: open the treasury and give. The list has a line for the treasury only when the clan
/// has finished every upgrade. Every step must show its own window before anything is pressed.
fn give(b: &Bot) -> Res<&'static str> {
    b.tap(INFO)?;
    let Some(line) = b.wait_for("capital_treasury_line", 0.8, INFO_LIST, 4.0, 0.5)? else {
        b.tap(INFO)?;
        b.wait(0.5)?;
        return Ok("no Capital Treasury in the list (the clan still has Capital upgrades open): nothing given");
    };
    b.tap(line)?;
    let Some(button) = b.wait_for("capital_treasury_button", 0.8, TREASURY_BUTTON, 8.0, 0.5)? else {
        keep_picture(b, "capital_no_treasury")?;
        return Ok("the Treasury button did not show");
    };
    b.wait(0.5)?;
    b.tap(button)?;
    if b.wait_for("capital_treasury_title", 0.8, TREASURY_TITLE, 6.0, 0.5)?.is_none() {
        keep_picture(b, "capital_no_treasury")?;
        return Ok("the Capital Treasury window did not open");
    }
    b.wait(0.5)?;
    let before = b.grab()?;
    let result = match contribute_button(b, &before) {
        None => "no Capital Gold to give",
        Some(at) => {
            b.tap(at)?;
            b.wait(2.5)?;
            if before.crop(GOLD).absdiff(&b.grab()?.crop(GOLD)).mean() > 4.0 {
                "Capital Gold contributed to the Capital Treasury"
            } else {
                // a window nobody has seen yet: keep a picture and leave
                keep_picture(b, "capital_contribute")?;
                "the Capital Gold did not change after Contribute"
            }
        }
    };
    close_treasury(b)?;
    Ok(result)
}

fn close_treasury(b: &Bot) -> Res<()> {
    if b.find("capital_treasury_title", 0.8, TREASURY_TITLE)?.is_some() {
        b.tap(TREASURY_CLOSE)?;
        b.wait(1.0)?;
    }
    Ok(())
}

/// The green Contribute button. It is grey without Capital Gold.
pub fn contribute_button(b: &Bot, f: &core3::Frame) -> Option<Pt> {
    let (x, y) = b.vision.find(f, "capital_contribute", 0.8, CONTRIBUTE)?;
    (share(f, (x - 80, y - 15, x + 80, y + 50), |h, s, _| h > 30 && h < 75 && s > 110) > 0.25).then_some((x, y + 15))
}
