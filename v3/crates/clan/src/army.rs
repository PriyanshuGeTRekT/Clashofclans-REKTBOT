//! The army for a Clan Games challenge: one troop or spell of the wanted kind goes in, as few units as possible go out,
//! and after the attack everything is as before. A saved army is simply selected again. The "Current Army" has no saved
//! copy, so there every change is written down and taken back.
use crate::{around, challenges, games::own, mean, share};
use core3::{points as p, say, Area, Bot, Config, Frame, Pt, Res, Vision};
use imgproc::{hsv, scale, Img, Interp};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// The army slot that means "whatever army is trained now".
const CURRENT: i64 = 8;
/// Cards in the army row are drawn at 0.8 of their size in the picker.
const ROW_SCALE: f64 = 0.8;
/// From the middle of a card in the army row to its minus button, and to the next card.
const MINUS: Pt = (37, -36);
const NEXT_CARD: i32 = 128;
const TROOP_ROW: Area = (690, 230, 1570, 370);
const SPELL_ROW: Area = (690, 345, 1570, 485);
const FOUND: f32 = 0.8;
/// Until the wanted troop fits: 30 archers for one Golem.
const MOST_REMOVALS: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Undo {
    spells: bool,
    /// units taken out, by picture name
    removed: BTreeMap<String, u32>,
    added: Option<String>,
}

pub(crate) fn strategy(c: &Config) -> String {
    c.text("SELECTED_ATTACK_STRATEGY").trim().to_lowercase()
}

/// The army the farm uses: Loot Maxxing can have one of its own.
fn slot(c: &Config) -> i64 {
    let own = c.int("LOOTMAX_ARMY_SLOT");
    if c.on("LOOTMAX_ENABLED") && own != CURRENT { own } else { c.int("SELECTED_ARMY_SLOT") }
}

fn is_current(b: &Bot) -> bool {
    slot(&b.cfg()) == CURRENT
}

/// The picker of troops or of spells, with the army row above it.
#[derive(Clone, Copy)]
struct Picker {
    spells: bool,
}

impl Picker {
    fn open(self, b: &Bot) -> Res<()> {
        b.tap(if self.spells { p::EDIT_ARMY_SPELL } else { p::EDIT_ARMY_TROOP })?;
        b.wait(0.8)
    }

    fn row(self) -> Area {
        if self.spells { SPELL_ROW } else { TROOP_ROW }
    }

    /// The minus of the first and the second card in the row.
    fn minus(self) -> [Pt; 2] {
        if self.spells {
            [p::EDIT_ARMY_SPELL_REMOVE1, p::EDIT_ARMY_SPELL_REMOVE2]
        } else {
            [p::EDIT_ARMY_TROOP_REMOVE1, p::EDIT_ARMY_TROOP_REMOVE2]
        }
    }

    fn in_row(self, b: &Bot, f: &Frame, unit: &str) -> Option<Pt> {
        row_card(&b.vision, f, unit, self.row())
    }

    /// Take one unit out. False when there is none to take. From the "Current Army" only units the bot can tell apart
    /// are taken, because it has to put them back; a Super Troop has no picture, so the next card is used.
    fn remove(self, b: &Bot, from: Pt) -> Res<bool> {
        let f = b.grab()?;
        if !is_current(b) {
            if has_minus(&f, from) {
                b.tap_exact(from)?;
                return Ok(true);
            }
            return Ok(false);
        }
        let mut at = from;
        while at.0 < self.row().2 && has_minus(&f, at) {
            if let Some(unit) = unit_at(&b.vision, &f, at, self.spells) {
                own(b, |o| *self.note(&mut o.undo).removed.entry(unit).or_default() += 1);
                b.tap_exact(at)?;
                return Ok(true);
            }
            at.0 += NEXT_CARD;
        }
        Ok(false)
    }

    fn note(self, undo: &mut Option<Undo>) -> &mut Undo {
        undo.get_or_insert_with(|| Undo { spells: self.spells, removed: BTreeMap::new(), added: None })
    }

    fn remove_some(self, b: &Bot, from: Pt, count: usize) -> Res<()> {
        for _ in 0..count {
            if !self.remove(b, from)? {
                break;
            }
            b.wait(0.2)?;
        }
        Ok(())
    }

    /// Make room before the search: as many units as the challenge's troop or spells need in the known armies, one in
    /// every other army. More goes out later when it does not fit.
    fn make_room(self, b: &Bot, spell_count: usize) -> Res<()> {
        let [first, second] = self.minus();
        let strategy = strategy(&b.cfg());
        let count = match (self.spells, strategy.as_str()) {
            (false, "dragon" | "thrower") => 2,
            (false, "sminion") => 3,
            (false, "valkyrie") => 4,
            (false, "sbarb") => 6,
            (true, "edragon" | "dragon") if spell_count >= 3 => {
                self.remove_some(b, first, 1)?;
                return self.remove_some(b, second, 1);
            }
            (true, "edragon" | "dragon" | "valkyrie" | "sminion" | "sbarb" | "thrower") => spell_count,
            _ => 1,
        };
        self.remove_some(b, first, count)
    }
}

fn row_picture(v: &Vision, unit: &str) -> Option<Img> {
    Some(scale(&v.get(unit)?.img, ROW_SCALE, ROW_SCALE, Interp::Area))
}

/// Where a troop or spell is in the army row.
pub fn row_card(v: &Vision, f: &Frame, unit: &str, row: Area) -> Option<Pt> {
    f.best(&row_picture(v, unit)?, row).filter(|h| h.score >= FOUND).map(|h| h.centre())
}

fn has_minus(f: &Frame, at: Pt) -> bool {
    let c = f.crop(around(at, 12, 12));
    if c.is_empty() {
        return false;
    }
    let m = c.mean();
    let spread = (c.d.iter().map(|&v| (v as f64 - m).powi(2)).sum::<f64>() / c.d.len() as f64).sqrt();
    hsv(&c).channel(2).mean() > 100.0 || spread > 30.0
}

/// Picture name of the card with this minus button.
fn unit_at(v: &Vision, f: &Frame, minus: Pt, spells: bool) -> Option<String> {
    let around = around((minus.0 - MINUS.0, minus.1 - MINUS.1), 75, 75);
    let group = v.group("army_edit");
    let names: Vec<&String> = group.keys().filter(|k| k.starts_with("edit_armyspell_") == spells).collect();
    names.par_iter().filter_map(|n| Some((f.best(&row_picture(v, n)?, around)?.score, *n)))
        .max_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 >= FOUND).map(|b| b.1.clone())
}

/// Scroll through the picker until the unit shows or the picker stands still.
fn search(b: &Bot, unit: &str) -> Res<Option<(Pt, Frame)>> {
    let mut last: Option<Img> = None;
    for step in 0..=p::EDIT_ARMY_SEARCH_MAX_SWIPES {
        if step > 0 {
            b.swipe(p::EDIT_ARMY_TROOP_STEP_SWIPE)?;
            b.wait(0.9)?;
        }
        let f = b.grab()?;
        let now = f.crop(p::EDIT_ARMY_REGION);
        if last.is_some_and(|l| l.absdiff(&now).mean() < 2.0) {
            break;
        }
        if let Some(at) = b.vision.find(&f, unit, FOUND, p::EDIT_ARMY_REGION) {
            return Ok(Some((at, f)));
        }
        last = Some(now);
    }
    Ok(None)
}

fn rewind(b: &Bot) -> Res<()> {
    for _ in 0..7 {
        b.swipe(p::EDIT_ARMY_TROOP_SWIPE_BACK)?;
        b.wait(0.35)?;
    }
    b.wait(0.5)
}

fn finish(b: &Bot) -> Res<()> {
    b.tap(p::EDIT_ARMY_DONE)?;
    b.wait(0.5)
}

/// A card without colour can't be tapped: no room for it, or not unlocked.
fn is_grey(f: &Frame, at: Pt) -> bool {
    mean(f, around(at, 10, 10), 1) < 8.0
}

/// White text below the card: its level, so it is unlocked.
fn is_unlocked(f: &Frame, at: Pt) -> bool {
    share(f, (at.0 - 28, at.1 + 38, at.0 + 28, at.1 + 66), |_, s, v| v > 225 && s < 50) > 0.02
}

/// (picture name of the unit, spells, how many the challenge asks for)
fn unit_of(challenge: &str) -> Option<(String, bool, usize)> {
    if let Some(troop) = challenge.strip_prefix("cgarmy_") {
        return Some((format!("edit_army_{troop}"), false, 1));
    }
    let (count, spell) = challenge.strip_prefix("cgspell_")?.split_once('_')?;
    let count = count.parse().ok().filter(|n| *n > 0)?;
    (!spell.is_empty()).then(|| (format!("edit_armyspell_{spell}"), true, count))
}

/// Change the army so that it has what the challenge asks for. When that fails `Own::reselect` is set.
pub(crate) fn edit(b: &Bot, challenge: &str) -> Res<()> {
    if challenges::in_strategy(&strategy(&b.cfg()), challenge)
        || own(b, |o| o.edited || o.in_army.as_deref() == Some(challenge)) {
        return Ok(());
    }
    let Some((unit, spells, count)) = unit_of(challenge) else { return Ok(()) };
    let name = challenges::short(challenge);
    if !select_base(b)? {
        say!("[CLAN GAME]Failed to reset army before edit");
        return Ok(());
    }
    b.wait(0.5)?;
    let picker = Picker { spells };
    picker.open(b)?;
    if picker.in_row(b, &b.grab()?, &unit).is_some() {
        say!("[CLAN GAME]{name} is in the army already");
        own(b, |o| o.in_army = Some(challenge.into()));
        return finish(b);
    }
    // from here on the army is not the base army any more, also when something interrupts the bot
    own(b, |o| o.reselect = true);
    picker.make_room(b, count)?;
    b.wait(0.6)?;
    let Some((at, mut f)) = search(b, &unit)? else {
        say!("[CLAN GAME]{name} was not found in the army editor, skipping");
        failed(b, challenge, false);
        return finish(b);
    };
    if is_grey(&f, at) && is_unlocked(&f, at) {
        for _ in 0..MOST_REMOVALS {
            if !picker.remove(b, picker.minus()[0])? {
                break;
            }
            b.wait(0.3)?;
            f = b.grab()?;
            if !is_grey(&f, at) {
                say!("[CLAN GAME]Removed extra units to fit {name}");
                break;
            }
        }
    }
    if is_grey(&f, at) {
        if is_unlocked(&f, at) {
            say!("[CLAN GAME]{name} still doesn't fit after removing more units");
        } else {
            say!("[CLAN GAME]{name} is not unlocked");
            never_again(b, challenge);
        }
        failed(b, challenge, true);
        return finish(b);
    }
    b.tap_small(at)?;
    b.wait(0.3)?;
    own(b, |o| {
        (o.edited, o.reselect, o.misses) = (true, false, 0);
        if is_current(b) {
            picker.note(&mut o.undo).added = Some(unit);
        }
    });
    finish(b)?;
    say!("[CLAN GAME]Army adjusted for challenge");
    Ok(())
}

/// The army can't be made ready for this challenge. When that is sure, or happens twice, the challenge is thrown away on
/// the next look and not started again; otherwise the bot would try for ever and never attack.
fn failed(b: &Bot, challenge: &str, sure: bool) {
    own(b, |o| {
        o.misses += 1;
        o.task = None;
        if sure || o.misses >= 2 {
            (o.unplayable, o.misses) = (true, 0);
            o.skipped.insert(challenges::family(challenge));
        }
    });
}

/// Keep in the settings of this account that a troop or spell is not unlocked. A spell has a challenge per number.
fn never_again(b: &Bot, challenge: &str) {
    let mut names = b.cfg().names("CG_DISABLED_CHALLENGES");
    names.push(challenge.into());
    if let Some((_, spell)) = challenge.strip_prefix("cgspell_").and_then(|s| s.split_once('_')) {
        let same = |k: &&String| k.strip_prefix("cgspell_").and_then(|s| s.split_once('_')).is_some_and(|s| s.1 == spell);
        names.extend(b.vision.group("clangames").keys().filter(same).cloned());
    }
    names.sort();
    names.dedup();
    b.save_setting("CG_DISABLED_CHALLENGES", names);
    say!("[CLAN GAME]{} challenges are switched off for {}", challenges::short(challenge), b.account().unwrap_or("this village".into()));
}

/// Select the saved army on the army screen, so that changes start from it. The list is never opened for the "Current
/// Army": left open, the next tap would hit a saved army.
fn select_base(b: &Bot) -> Res<bool> {
    let slot = slot(&b.cfg());
    if slot == CURRENT {
        return Ok(true);
    }
    say!("[CLAN GAME]Resetting army to base configuration");
    let list = b.find("army_dropdown", 0.9, (400, 0, 1200, 450))?;
    if let Some(at) = list {
        b.tap(at)?;
        b.wait(0.3)?;
    }
    let bars = b.wait_until(if list.is_some() { 2.0 } else { 0.0 }, 0.4, |b, f| {
        Ok(Some(b.vision.army_bars(f)).filter(|v| !v.is_empty()))
    })?.unwrap_or_default();
    let Some(bar) = usize::try_from(slot).ok().and_then(|i| bars.get(i)) else {
        say!("[CLAN GAME]The saved army was not found in the list");
        if let Some(at) = list {
            b.tap(at)?;
            b.wait(0.3)?;
        }
        return Ok(false);
    };
    b.tap(*bar)?;
    b.wait(0.5)?;
    // "Use this army?", and once more when it replaces changes
    for _ in 0..2 {
        let Some(okay) = b.vision.find_okay(&b.grab()?) else { break };
        b.tap(okay)?;
        b.wait(0.5)?;
    }
    Ok(true)
}

/// Take back what was changed in the "Current Army".
pub(crate) fn undo(b: &Bot) -> Res<()> {
    let Some(undo) = own(b, |o| o.undo.clone()) else { return Ok(()) };
    say!("[CLAN GAME]Restoring current army after challenge edit");
    let picker = Picker { spells: undo.spells };
    picker.open(b)?;
    if let Some(added) = &undo.added {
        if let Some(at) = picker.in_row(b, &b.grab()?, added) {
            b.tap_exact((at.0 + MINUS.0, at.1 + MINUS.1))?;
            b.wait(0.5)?;
        } else {
            say!("[CLAN GAME]Restore: {} is not in the army any more", unit_name(added));
        }
    }
    let mut whole = true;
    for (unit, count) in &undo.removed {
        rewind(b)?;
        let Some((at, _)) = search(b, unit)? else {
            say!("[CLAN GAME]Restore: {} not found in picker", unit_name(unit));
            whole = false;
            continue;
        };
        for _ in 0..*count {
            b.tap_small(at)?;
            b.wait(0.3)?;
        }
    }
    finish(b)?;
    own(b, |o| o.undo = None);
    say!("[CLAN GAME]Current army {}", if whole { "restored" } else { "only partially restored" });
    Ok(())
}

fn unit_name(key: &str) -> String {
    key.trim_start_matches("edit_armyspell_").trim_start_matches("edit_army_").replace('_', " ")
}

/// Close the army windows by their red X, the picker first. A tap on an empty place would land inside them.
pub(crate) fn close_windows(b: &Bot) -> Res<()> {
    for _ in 0..3 {
        b.tap(p::HOME_ARMY_TAB_CLOSE)?;
        b.wait(0.8)?;
        if b.is_home()? {
            break;
        }
    }
    Ok(())
}

// ---- Super Troop from the clan ----

/// Ask the clan for the Super Troop of the challenge. False when it could not be chosen and windows are still open.
pub(crate) fn request_super(b: &Bot, challenge: &str) -> Res<bool> {
    let name = challenges::short(challenge);
    if own(b, |o| o.requested) {
        if send_request(b)? {
            say!("[CLAN GAME]Troop request sent: {name}");
        } else {
            say!("[CLAN GAME]Request button not found");
        }
        return Ok(true);
    }
    // troops in the Clan Castle leave no room for others: remove them. The Okay is that question's only when it was not
    // there before.
    if b.vision.find_okay(&b.grab()?).is_none() {
        b.tap(p::CC_TRASH)?;
        b.wait(0.5)?;
        if let Some(okay) = b.vision.find_okay(&b.grab()?) {
            b.tap(okay)?;
            b.wait(0.5)?;
        }
    }
    let Some(button) = b.vision.request_button(&b.grab()?, false) else {
        say!("[CLAN GAME]Request button not found, will retry");
        return Ok(true);
    };
    b.tap(button)?;
    b.wait(0.5)?;
    b.tap(p::CC_EDIT)?;
    b.wait(0.5)?;
    say!("[CLAN GAME]Setting up request: {name}");
    let picture = challenge.replacen("cgsuper_", "army_super_", 1);
    if !choose_troop(b, &picture)? {
        say!("[CLAN GAME]Unable to select {name}, skipping");
        failed(b, challenge, false);
        return Ok(false);
    }
    b.tap(p::CC_CONFIRM)?;
    b.wait(0.3)?;
    own(b, |o| (o.requested, o.misses) = (true, 0));
    b.tap(p::HOME_SEND_TROOP_REQUEST)?;
    b.wait(0.4)?;
    send_request(b)?;
    say!("[CLAN GAME]Troop request sent: {name}");
    Ok(true)
}

fn send_request(b: &Bot) -> Res<bool> {
    let Some(button) = b.vision.request_button(&b.grab()?, true) else { return Ok(false) };
    b.tap(button)?;
    b.wait(0.3)?;
    b.tap(p::HOME_SEND_TROOP_REQUEST)?;
    b.wait(0.4)?;
    Ok(true)
}

/// Look through the pages of the request twice, and tap the troop until its card turns grey: no more fit.
fn choose_troop(b: &Bot, picture: &str) -> Res<bool> {
    let area = p::CC_REQUEST_REGION;
    for pass in 0..2 {
        if pass > 0 {
            say!("[CLAN GAME]Troop not found, retrying");
            b.swipe(p::CC_SWIPE_BACK)?;
            b.wait(2.0)?;
        }
        for _ in 0..6 {
            if let Some(at) = b.find(picture, 0.8, area)? {
                let spot = (area.0.max(at.0 - 15), area.1.max(at.1 - 15), area.2.min(at.0 + 15), area.3.min(at.1 + 15));
                for _ in 0..20 {
                    b.tap_small(at)?;
                    b.wait(0.2)?;
                    if mean(&*b.grab()?, spot, 1) < 40.0 {
                        break;
                    }
                }
                return Ok(true);
            }
            b.swipe(p::CC_SWIPE)?;
            b.wait(2.0)?;
        }
    }
    Ok(false)
}
