//! Clan War and League attacks: village, war map, the base the game recommends, Attack!. The attack is spent with that tap,
//! so all of this is off unless the user switched it on, and limited per war.
use crate::{battle, STRATEGIES};
use core3::{lost, paths, say, zoom, Area, Bot, Pt, Res};
use std::collections::HashMap;

const HEADER: Area = (600, 100, 1000, 200);
const LEFT: Area = (550, 180, 1050, 280);
const MAP: Area = (180, 230, 1420, 890);
/// the window opens beside its base, so the button can be anywhere on the map
const POPUP: Area = (180, 200, 1500, 890);
/// the words stand this far below their base
const BASE_ABOVE: i32 = 92;
const LOOK_AGAIN: f64 = 1800.0;
/// with every attack used the next war is far away
const NEXT_WAR: f64 = 3.0 * 3600.0;
/// a battle day: older attacks belong to another war
const DAY: f64 = 24.0 * 3600.0;
/// 30 bases took 11
const SWIPES: usize = 16;

/// Attacks made and when the first one was, per account. Kept over a restart of the bot.
#[derive(Default)]
struct Wars {
    loaded: bool,
    made: HashMap<String, (i64, f64)>,
}

fn file() -> std::path::PathBuf {
    paths::data("logs/war_state.json")
}

fn made<R>(b: &Bot, use_it: impl FnOnce(&mut (i64, f64)) -> R) -> R {
    let (who, now) = (b.account().unwrap_or_default(), b.now());
    b.kept::<Wars, _>(|w| {
        if !std::mem::replace(&mut w.loaded, true) {
            w.made = std::fs::read(file()).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
        }
        let m = w.made.entry(who).or_default();
        if m.0 > 0 && now - m.1 >= DAY {
            m.0 = 0;
        }
        let before = *m;
        let r = use_it(m);
        if *m != before {
            let text = serde_json::to_vec(&w.made).unwrap_or_default();
            if let Err(e) = paths::write_whole(&file(), &text) {
                say!("[WAR] The attack count could not be saved: {e}");
            }
        }
        r
    })
}

/// Is it time to look at the war?
pub fn due(b: &Bot) -> bool {
    let c = b.cfg();
    let most = match c.int("WAR_MAX_ATTACKS") { n if n > 0 => n, _ => 2 };
    c.on("WAR_ATTACKS_ENABLED") && b.due("war") && made(b, |m| m.0) < most
}

/// From the village: make one war attack when it is Battle Day and one is left. True when it attacked.
pub fn run(b: &Bot) -> Res<bool> {
    if !due(b) {
        return Ok(false);
    }
    b.later("war", LOOK_AGAIN);
    if b.cant_zoom() {
        say!("[WAR] The bot can't zoom out right now, so no war attack is used up, next look in 30 min");
        return Ok(false);
    }
    let Some(button) = b.find("war_icon_home", 0.8, (0, 500, 220, 660))? else {
        say!("[WAR] No war button on the home village (no war running, or this account is not in it), next look in 30 min");
        return Ok(false);
    };
    b.tap(button)?;
    b.wait(4.0)?;
    let f = b.grab()?;
    if b.vision.find(&f, "war_battle_day", 0.8, HEADER).is_none() {
        return skip(b, "War is not on Battle Day");
    }
    if b.vision.find(&f, "war_attacks_remaining", 0.8, LEFT).is_none() {
        b.later("war", NEXT_WAR);
        return skip(b, "No war attacks remaining, next look in 3 h");
    }
    let Some(words) = recommended(b, f)? else {
        return skip(b, "The game shows no \"Recommended target\" on the enemy map (nothing left worth attacking)");
    };
    let target = (words.0, words.1 - BASE_ABOVE);
    say!("[WAR] Recommended target at {target:?}");
    b.tap(target)?;
    b.wait(2.0)?;
    let Some(go) = b.find("war_attack_button", 0.8, POPUP)? else {
        b.save_picture(&b.grab()?, "war_no_attack");
        return skip(b, "Target popup has no Attack! button (attacked already or not allowed)");
    };
    let strategy = strategy(b, "WAR_ATTACK_STRATEGY");
    say!("[WAR] Attacking with {strategy}");
    // counted before the tap: from here on the attack can be spent, whatever comes next
    let now = b.now();
    made(b, |m| *m = (m.0 + 1, if m.0 == 0 { now } else { m.1 }));
    b.later("war", 0.0);
    b.tap(go)?;
    load(b, 30.0, "the war battle did not load")?;
    if let Some(r) = battle(b, "war", &strategy, [0; 3])? {
        say!("[WAR] War attack finished: {} star(s)", r.stars);
        if !b.is_home()? {
            leave(b)?;
        }
    }
    Ok(true)
}

/// Wait for a battle that starts zoomed in, and zoom out: otherwise every troop would land in the red zone.
pub(crate) fn load(b: &Bot, seconds: f64, why: &str) -> Res<()> {
    if b.wait_until(seconds, 1.0, |b, f| Ok(b.vision.is_battle(f).then_some(())))?.is_none() {
        return lost(why);
    }
    zoom::out(b)?;
    b.wait(0.8)
}

/// The strategy for a kind of battle; without one of its own, the one for farming.
pub(crate) fn strategy(b: &Bot, key: &str) -> String {
    let c = b.cfg();
    let own = c.text(key);
    let s = if own.is_empty() || own == "same" { c.text("SELECTED_ATTACK_STRATEGY") } else { own };
    if STRATEGIES.contains(&s.as_str()) { s } else { "edragon".into() }
}

fn skip(b: &Bot, why: &str) -> Res<bool> {
    say!("[WAR] {why}, skipping");
    leave(b)?;
    Ok(false)
}

fn leave(b: &Bot) -> Res<()> {
    let at = b.find("war_return_home", 0.8, (0, 700, 260, 900))?;
    b.tap(at.unwrap_or((104, 822)))?;
    b.wait(1.0)?;
    match b.wait_until(20.0, 1.0, |b, f| Ok(b.vision.is_home(f).then_some(())))? {
        Some(()) => Ok(()),
        None => lost("the war map did not close"),
    }
}

/// The words "Recommended target", scrolling the enemy map to its end.
fn recommended(b: &Bot, mut f: core3::Frame) -> Res<Option<Pt>> {
    for step in 0..=SWIPES {
        if let Some(at) = b.vision.find(&f, "war_recommended_target", 0.8, MAP) {
            return Ok(Some(at));
        }
        if step == SWIPES {
            break;
        }
        b.swipe((600, 700, 600, 330, 500))?;
        b.wait(1.0)?;
        let now = b.grab()?;
        let (old, new) = (f.crop(MAP), now.crop(MAP));
        let moved = old.d.iter().zip(&new.d).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f64 / old.d.len().max(1) as f64;
        if moved < 4.0 {
            break;
        }
        f = now;
    }
    Ok(None)
}
