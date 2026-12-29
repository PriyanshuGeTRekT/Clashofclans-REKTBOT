//! Clan Games: open them, start the best challenge this bot can play, throw away what it can't, and get the army ready.
//! At most one challenge runs at a time; the first tile of the window is the running one.
use crate::{army, challenges, keep_picture, tiles};
use core3::{points as p, say, Area, Bot, Config, Frame, Gate, Pt, Res};
use imgproc::{scale, Interp};
use std::collections::{BTreeMap, BTreeSet};
use tiles::{Kind, Tile};

const LOOK: &str = "clan_games";
/// The wait after a challenge is thrown away is 10 minutes.
const COOLDOWN: f64 = 600.0;
const NOT_OPEN_AGAIN: f64 = 1800.0;
/// Everything is done: look again after this long, new Clan Games may have begun.
const DONE_FOR: f64 = 12.0 * 3600.0;
/// A challenge that was only started to be thrown away is gone by itself after this long.
const THROWN_FOR: f64 = 1800.0;
/// A challenge that was seen running can still be running this long after.
const RUNS_FOR: f64 = 6.0 * 3600.0;
/// Attacks in a row for a challenge while the window can't be read.
const BLIND_ATTACKS: u32 = 3;
/// The attacks don't use Clan Castle troops, so a Super Troop challenge may never end by itself.
const SUPER_ATTACKS: u32 = 6;

const EVENTS_BUTTON: Area = (200, 770, 860, 900);
const EVENTS_TITLE: Area = (650, 30, 950, 105);
const EVENTS_WINDOW: Area = (240, 110, 1360, 860);
const EVENTS_CLOSE: Pt = (1320, 66);

/// What the last look at the window told.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Seen {
    #[default]
    Unknown,
    Running,
    Cooldown,
    /// no challenge fits, nothing is thrown away
    NothingFits,
    /// all points, or as many as the player wants
    Finished,
    NotOpen,
}

/// What the running challenge asks of the army.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Task {
    /// a troop or spell in the army: picture name of the challenge
    Edit(String),
    /// a Super Troop in the Clan Castle: picture name of the challenge
    Super(String),
}

/// What is remembered for each account.
#[derive(Default)]
pub(crate) struct Own {
    seen: Seen,
    pub task: Option<Task>,
    /// the clan request asks for the right Super Troop
    pub requested: bool,
    super_attacks: u32,
    /// challenges this army can't do, by family
    pub skipped: BTreeSet<String>,
    /// the running challenge can't be played: throw it away
    pub unplayable: bool,
    /// tries in a row that could not get the army ready
    pub misses: u32,
    /// the army has the challenge's troop or spell now
    pub edited: bool,
    /// the base army has to be selected again
    pub reselect: bool,
    /// how to put the "Current Army" back
    pub undo: Option<army::Undo>,
    /// a challenge whose troop or spell the player's own army has
    pub in_army: Option<String>,
    /// until when nothing is left to do, and the wanted points that was decided for
    finished: Option<(f64, i64)>,
    /// when a challenge was started only to be thrown away
    thrown: f64,
    /// when a challenge was started or last seen running
    running: f64,
    /// looks in a row without Clan Games in the Events window, and since when
    not_there: (u32, f64),
    /// how often in a row the opened window could not be read
    no_window: u32,
    not_opened: u32,
    again: u32,
    blind: u32,
    pictured: bool,
    why: &'static str,
    points: Option<i64>,
}

/// Which accounts have nothing left to do, and when the others can start a challenge again.
#[derive(Default)]
struct Accounts {
    done: BTreeSet<String>,
    ready_at: BTreeMap<String, f64>,
}

pub(crate) fn own<R>(b: &Bot, f: impl FnOnce(&mut Own) -> R) -> R {
    b.kept_own(f)
}

pub fn active(b: &Bot) -> bool {
    let c = b.cfg();
    c.on("CLAN_GAMES") && !c.on("HOME_ATTACK_ONLY")
}

fn finished(b: &Bot) -> bool {
    let (now, wanted) = (b.now(), b.cfg().int("CG_STOP_AT"));
    own(b, |o| o.finished.is_some_and(|(until, at)| now < until && at == wanted))
}

// ---- the round at home ----

/// Look at the Clan Games when it is time: start, keep or throw away a challenge. Call it in the home village.
pub fn run(b: &Bot) -> Res<()> {
    if !active(b) || finished(b) || !b.due(LOOK) {
        return Ok(());
    }
    say!("[CLAN GAME]Checking challenges");
    own(b, |o| o.seen = Seen::Unknown);
    let from_events = open_from_events(b)?;
    if from_events != Opened::Yes {
        let Some(building) = find_building(b)? else {
            not_opened(b, from_events == Opened::NotThere);
            return Ok(());
        };
        b.tap(building)?;
        b.wait(3.0)?;
    }
    own(b, |o| o.not_opened = 0);
    look(b)?;
    close(b)?;
    b.wait(0.5)
}

#[derive(PartialEq)]
enum Opened {
    Yes,
    NotThere,
    Unknown,
}

/// The building looks different per scenery and season and can be hidden, so the card in the Events window is used.
fn open_from_events(b: &Bot) -> Res<Opened> {
    let Some(button) = b.find("ui_events_button", 0.75, EVENTS_BUTTON)? else { return Ok(Opened::Unknown) };
    b.tap(button)?;
    // a window that is still opening must not pass for "not running"
    if b.wait_for("events_title", 0.8, EVENTS_TITLE, 10.0, 0.5)?.is_none() {
        return Ok(Opened::Unknown);
    }
    b.wait(1.5)?;
    let mut card = false;
    let mut f = b.grab()?;
    for page in 0..3 {
        if page > 0 {
            b.swipe((800, 700, 800, 350, 500))?;
            b.wait(1.0)?;
            f = b.grab()?;
        }
        let Some((_, y)) = b.vision.find(&f, "cg_event_title", 0.8, EVENTS_WINDOW) else { continue };
        card = true;
        // the button of the same card, which is about 250 px high
        let row = (900, y, EVENTS_WINDOW.2, EVENTS_WINDOW.3.min(y + 235));
        if let Some(open) = b.vision.find(&f, "cg_event_open", 0.8, row) {
            b.tap(open)?;
            b.wait(3.0)?;
            return Ok(Opened::Yes);
        }
    }
    let still_there = b.vision.find(&f, "events_title", 0.8, EVENTS_TITLE).is_some();
    b.tap(EVENTS_CLOSE)?;
    b.wait(1.0)?;
    Ok(if card || !still_there { Opened::Unknown } else { Opened::NotThere })
}

/// The Clan Games building; zoomed out it is drawn up to a tenth larger than its pictures.
fn find_building(b: &Bot) -> Res<Option<Pt>> {
    b.swipe(p::BUILDER_SWIPE_UP)?;
    b.wait(1.0)?;
    Ok(building_on(b, &b.grab()?))
}

pub fn building_on(b: &Bot, f: &Frame) -> Option<Pt> {
    ["clangames_start3", "clangames_start1", "clangames_start2"].iter().filter_map(|k| b.vision.get(k)).flat_map(|t| {
        [1.0, 1.05, 1.1, 0.95, 0.9, 0.85].map(|s| f.best(&scale(&t.img, s, s, Interp::Cubic), f.whole()))
    }).flatten().filter(|h| h.score >= 0.75).max_by(|a, b| a.score.total_cmp(&b.score)).map(|h| h.centre())
}

fn not_opened(b: &Bot, not_there: bool) {
    let (now, c) = (b.now(), b.cfg());
    let tries = own(b, |o| {
        o.why = if not_there { "not running now" } else { "could not be opened" };
        o.not_opened += 1;
        o.not_opened
    });
    // one miss can be a slow window: look again next time
    let rest = if c.on("CG_ONLY") { COOLDOWN } else { NOT_OPEN_AGAIN };
    let later = if tries >= 2 { format!(", next look in {} min", rest / 60.0) } else { String::new() };
    say!("[CLAN GAME]Clan Games: {}{later}", own(b, |o| o.why));
    if tries >= 2 {
        b.later(LOOK, rest);
    }
    if not_there {
        // the bot stops on this with "Only play for Clan Games": it has to be seen three times, over some minutes
        own(b, |o| {
            if o.not_there.0 == 0 {
                o.not_there.1 = now;
            }
            o.not_there.0 += 1;
            if o.not_there.0 >= 3 && now - o.not_there.1 >= COOLDOWN / 2.0 {
                o.seen = Seen::NotOpen;
            }
        });
    } else if play_on(b, "Clan Games could not be opened") {
        b.later(LOOK, 0.0);
    }
}

/// The window can't be read now, but a challenge was running on the last look: attack on for it, a few times.
fn play_on(b: &Bot, why: &str) -> bool {
    let now = b.now();
    let on = own(b, |o| {
        let on = now - o.running <= RUNS_FOR && o.blind < BLIND_ATTACKS;
        if on {
            o.blind += 1;
            o.seen = Seen::Running;
        }
        on
    });
    if on {
        say!("[CLAN GAME]{why}. A challenge was running on the last look, so the bot keeps attacking for it");
    }
    on
}

// ---- in the window ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shown {
    Cooldown,
    Running,
    /// no challenge runs
    List,
}

/// What the window shows once it is there, None when it did not show in time.
fn shown(b: &Bot, seconds: f64) -> Res<Option<Shown>> {
    let mut sure = 0;
    let found = b.wait_until(seconds, 0.5, |b, f| {
        if find(b, f, "ui_cooldown").is_some() {
            return Ok(Some(Shown::Cooldown));
        }
        if tiles::running(f) {
            return Ok(Some(Shown::Running));
        }
        if tiles::failed(f).is_some() || tiles::all_done(&b.vision, f) {
            return Ok(Some(Shown::List));
        }
        // "none runs" is only believed when it is seen twice: the window can still be filling in
        sure = if tiles::edges(f).is_empty() { 0 } else { sure + 1 };
        Ok((sure >= 2).then_some(Shown::List))
    })?;
    Ok(found.or((sure > 0).then_some(Shown::List)))
}

fn find(b: &Bot, f: &Frame, key: &str) -> Option<Pt> {
    b.vision.find(f, key, 0.8, p::CLAN_GAMES_REGION)
}

/// Wait for a button. A tap while its panel still moves is ignored, so its place is read again a moment later.
fn wait_button(b: &Bot, key: &str, seconds: f64) -> Res<Option<Pt>> {
    let Some(at) = b.wait_for(key, 0.8, p::CLAN_GAMES_REGION, seconds, 0.3)? else { return Ok(None) };
    b.wait(0.4)?;
    Ok(Some(b.find(key, 0.8, p::CLAN_GAMES_REGION)?.unwrap_or(at)))
}

fn look(b: &Bot) -> Res<()> {
    let Some(mut now_shown) = shown(b, 10.0)? else {
        let times = own(b, |o| {
            o.why = "the window did not show";
            o.no_window += 1;
            o.no_window
        });
        picture_once(b)?;
        let on = play_on(b, "The Clan Games window could not be read");
        // with only the Clan Games on, `only_gate` decides how long to wait
        if on || times < 2 || b.cfg().on("CG_ONLY") {
            say!("[CLAN GAME]The Clan Games window did not show, trying again next time");
        } else {
            let minutes = (times * 5).min(30);
            b.later(LOOK, minutes as f64 * 60.0);
            say!("[CLAN GAME]The Clan Games window did not show {times} times, trying again in {minutes} minutes");
        }
        return Ok(());
    };
    own(b, |o| {
        o.not_there = (0, 0.0);
        o.no_window = 0;
    });
    if now_shown == Shown::Running && just_completed(b)? {
        now_shown = Shown::List;
    }
    match now_shown {
        Shown::Cooldown => {
            say!("[CLAN GAME]Cooldown active");
            nothing_runs(b, Seen::Cooldown);
            Ok(())
        }
        Shown::Running => running(b),
        Shown::List => choose(b),
    }
}

/// Returns whether a challenge was running on an earlier look.
fn nothing_runs(b: &Bot, seen: Seen) -> bool {
    own(b, |o| {
        let ran = o.running > 0.0;
        (o.seen, o.thrown, o.running, o.super_attacks) = (seen, 0.0, 0.0, 0);
        (o.task, o.requested) = (None, false);
        ran
    })
}

fn seen_running(b: &Bot) {
    let now = b.now();
    own(b, |o| (o.running, o.blind, o.seen) = (now, 0, Seen::Running));
}

fn picture_once(b: &Bot) -> Res<()> {
    if !own(b, |o| std::mem::replace(&mut o.pictured, true)) {
        keep_picture(b, "clan_games")?;
    }
    Ok(())
}

/// A completed challenge stays yellow with a green check for a moment, then its points are added.
fn just_completed(b: &Bot) -> Res<bool> {
    if !tiles::checked(&b.grab()?) {
        return Ok(false);
    }
    b.wait(0.7)?;
    let gone = b.wait_until(5.3, 0.7, |_, f| Ok((!tiles::running(f)).then_some(())))?.is_some();
    if gone {
        say!("[CLAN GAME]Challenge completed");
        b.wait(1.5)?;
    }
    Ok(gone)
}

fn running(b: &Bot) -> Res<()> {
    say!("[CLAN GAME]Challenge in progress");
    seen_running(b);
    let now = b.now();
    if own(b, |o| std::mem::take(&mut o.unplayable) || now - o.thrown < THROWN_FOR) {
        say!("[CLAN GAME]Trashing unavailable challenge");
        return throw_away_running(b);
    }
    let Some((name, _)) = tiles::running_name(&b.vision, &b.grab()?) else { return Ok(()) };
    describe(&name);
    if name.starts_with("cgsuper_") {
        let attacks = own(b, |o| {
            let task = Some(Task::Super(name.clone()));
            if o.task != task {
                (o.task, o.requested, o.super_attacks) = (task, false, 0);
            }
            o.super_attacks += 1;
            o.super_attacks
        });
        if attacks > SUPER_ATTACKS {
            say!("[CLAN GAME]{} is not done after {SUPER_ATTACKS} attacks (Clan Castle troops are not deployed), trashing",
                 challenges::short(&name));
            own(b, |o| o.skipped.insert(challenges::family(&name)));
            return throw_away_running(b);
        }
    } else if needs_edit(&name) {
        own(b, |o| (o.task, o.requested) = (Some(Task::Edit(name)), false));
    }
    Ok(())
}

fn needs_edit(name: &str) -> bool {
    name.starts_with("cgarmy_") || name.starts_with("cgspell_")
}

fn describe(name: &str) {
    let kind = match name.split('_').next() {
        Some("cgarmy") => "Troop challenge",
        Some("cgspell") => "Spell challenge",
        Some("cghero") => "Hero challenge",
        Some("cgsuper") => "Super troop request",
        _ => "Challenge",
    };
    say!("[CLAN GAME]{kind}: {}", challenges::short(name));
}

/// Nothing runs: remove one that failed, start the best one, or do what the player wants when none fits.
fn choose(b: &Bot) -> Res<()> {
    let ran = nothing_runs(b, Seen::Unknown);
    let c = b.cfg();
    remove_failed(b)?;
    let f = b.grab()?;
    if tiles::all_done(&b.vision, &f) {
        say!("[CLAN GAME]ClanGames finished, skipping");
        done(b, &c);
        return Ok(());
    }
    let (points, stop_at) = (tiles::own_points(&b.vision, &f), c.int("CG_STOP_AT"));
    own(b, |o| o.points = points.or(o.points));
    if let Some(n) = points.filter(|n| stop_at > 0 && *n >= stop_at) {
        say!("[CLAN GAME]You have {n} points, the bot stops at {stop_at}");
        done(b, &c);
        return Ok(());
    }

    let mut page = tiles::read(&b.vision, &f);
    let mut best = best_challenge(b, &c, &f, &page, false);
    let mut any_there = page.iter().any(can_start);
    if best.is_none() {
        say!("[CLAN GAME]No challenges found, scanning");
        b.swipe(p::CLAN_GAMES_SWIPE)?;
        b.wait(0.8)?;
        let f = b.grab()?;
        page = tiles::read(&b.vision, &f);
        any_there |= page.iter().any(can_start);
        best = best_challenge(b, &c, &f, &page, false);
        if best.is_none() && c.text("CG_NOTHING") == "best" {
            best = best_challenge(b, &c, &f, &page, true);
            if best.is_some() {
                say!("[CLAN GAME]No challenge you ticked is there, taking the best other one");
            }
        }
    }
    if let Some((name, at)) = best {
        return start(b, &name, at);
    }

    // While a challenge runs the other tiles are grey. Without one to press, something runs or the page was not read.
    if (!any_there || ran) && running_by_panel(b)? {
        say!("[CLAN GAME]A challenge is still running, playing on");
        seen_running(b);
        return Ok(());
    }
    if !any_there {
        own(b, |o| o.why = "no challenge could be read");
        say!("[CLAN GAME]No challenge could be read, trying again next time");
        return picture_once(b);
    }
    if c.text("CG_NOTHING") != "swap" {
        let minutes = look_minutes(&c);
        say!("[CLAN GAME]No challenge that fits now, nothing is thrown away. Next look in {minutes} min");
        own(b, |o| o.seen = Seen::NothingFits);
        if !c.on("CG_ONLY") {
            b.later(LOOK, minutes as f64 * 60.0);
        }
        return Ok(());
    }
    if ran {
        // the look at the first panel went back to the top of the list
        let top = tiles::read(&b.vision, &b.grab()?);
        if top.iter().any(can_start) {
            page = top;
        }
    }
    swap_one(b, &page)
}

fn done(b: &Bot, c: &Config) {
    let until = b.now() + DONE_FOR;
    own(b, |o| (o.seen, o.finished) = (Seen::Finished, Some((until, c.int("CG_STOP_AT")))));
}

fn look_minutes(c: &Config) -> i64 {
    match c.int("CG_LOOK_MINUTES") {
        0 => 10,
        n => n.max(1),
    }
}

fn can_start(t: &Tile) -> bool {
    matches!(t.kind, Kind::Home | Kind::BuilderBase)
}

/// The best challenge that may be played. `anything`: also those that are not ticked or give too few points, but never
/// those this army can't do.
fn best_challenge(b: &Bot, c: &Config, f: &Frame, page: &[Tile], anything: bool) -> Option<(String, Pt)> {
    let picked = challenges::picked(c);
    let mut never: BTreeSet<String> = c.names("CG_DISABLED_CHALLENGES").iter().map(|n| challenges::family(n)).collect();
    never.extend(own(b, |o| o.skipped.clone()));
    let supers = c.on("CG_TROOP_CHALLENGES");
    let wanted = |name: &str| {
        let family = challenges::family(name);
        let ticked = picked.as_ref().map(|p| p.contains(family.as_str()));
        !never.contains(&family) && match name.split('_').next() {
            Some("cgsuper") => ticked.unwrap_or(supers),
            // they need a hero that is not being upgraded: only when the player ticks them
            Some("cghero") => ticked == Some(true),
            _ => anything || ticked != Some(false),
        }
    };
    if page.is_empty() {
        // no frame was recognised: look for a picture anywhere on the page
        let search = |needed, supers: bool| tiles::best_in(&b.vision, f, p::CLAN_GAMES_REGION, needed,
            |n| n.starts_with("cgsuper_") == supers && wanted(n)).map(|(name, at, _)| (name, at));
        return supers.then(|| search(0.85, true)).flatten().or_else(|| search(0.94, false));
    }
    let least = if anything { 0 } else { c.int("CG_MIN_POINTS") };
    let easy = c.text("CG_FIRST") == "easy";
    let best = page.iter().filter_map(|t| Some((t, t.name.as_deref()?)))
        // points that can't be read count as enough
        .filter(|(t, name)| t.kind == Kind::Home && wanted(name) && (t.points == 0 || t.points >= least))
        .max_by(|(s, a), (t, b)| {
            let rank = |t: &Tile, n: &str| (supers && n.starts_with("cgsuper_"), if easy { -challenges::effort(n) } else { 0 }, t.points);
            rank(s, a).cmp(&rank(t, b)).then(s.score.total_cmp(&t.score))
        })?;
    let points = if best.0.points > 0 { format!(" for {} points", best.0.points) } else { String::new() };
    say!("[CLAN GAME]{} challenges read, best: {}{points}", page.len(), challenges::short(best.1));
    Some((best.1.to_string(), best.0.at))
}

fn start(b: &Bot, name: &str, at: Pt) -> Res<()> {
    say!("[CLAN GAME]Starting {}", challenges::short(name));
    b.tap(at)?;
    b.wait(0.5)?;
    if let Some(button) = wait_button(b, "ui_start", 3.0)? {
        b.tap(button)?;
        b.wait(0.5)?;
        let task = if name.starts_with("cgsuper_") {
            Some(Task::Super(name.into()))
        } else {
            needs_edit(name).then(|| Task::Edit(name.into()))
        };
        own(b, |o| o.task = task);
        seen_running(b);
    } else if running_by_panel(b)? {
        say!("[CLAN GAME]A challenge is running already, playing on");
        seen_running(b);
    } else {
        own(b, |o| o.why = "the Start button did not show");
        say!("[CLAN GAME]The Start button did not show, trying again next time");
    }
    Ok(())
}

/// Ask the game: open the first challenge. Only a running one has a Trash button, which is not pressed here.
fn running_by_panel(b: &Bot) -> Res<bool> {
    let (x1, y1, x2, y2, _) = p::CLAN_GAMES_SWIPE;
    for _ in 0..2 {
        b.swipe((x2, y2, x1, y1, 300))?;
        b.wait(0.6)?;
    }
    b.tap(tiles::first_tile())?;
    b.wait(0.6)?;
    Ok(wait_button(b, "ui_trash", 3.0)?.is_some())
}

fn remove_failed(b: &Bot) -> Res<()> {
    let Some(at) = tiles::failed(&b.grab()?) else { return Ok(()) };
    say!("[CLAN GAME]Challenge failed");
    b.tap(at)?;
    b.wait(1.0)?;
    let Some(trash) = wait_button(b, "ui_trash", 3.0)? else { return Ok(()) };
    say!("[CLAN GAME]Removing failed challenge");
    b.tap(trash)?;
    b.wait(1.0)?;
    let f = b.grab()?;
    if let Some(okay) = find(b, &f, "ui_okay") {
        b.tap(okay)?;
        return b.wait(1.0);
    }
    if tiles::running(&f) || tiles::failed(&f).is_some() {
        // the tap came while the panel still moved
        b.tap(tiles::first_tile())?;
        b.wait(1.0)?;
        press_trash(b)?;
    }
    Ok(())
}

/// Start a challenge only to throw it away, so the clan gets a new one. A Builder Base one first: it is no loss.
fn swap_one(b: &Bot, page: &[Tile]) -> Res<()> {
    say!("[CLAN GAME]No suitable challenges, trashing challenge");
    own(b, |o| o.seen = Seen::Cooldown);
    let spare = page.iter().filter(|t| can_start(t)).min_by_key(|t| t.kind != Kind::BuilderBase).map(|t| t.at);
    let Some(at) = spare.or(find(b, &b.grab()?, "ui_challenge")) else { return Ok(()) };
    b.tap(at)?;
    b.wait(0.5)?;
    let Some(button) = wait_button(b, "ui_start", 3.0)? else {
        own(b, |o| (o.seen, o.why) = (Seen::Unknown, "the Start button did not show"));
        return Ok(());
    };
    // from here on it is never played, and thrown away on the next look when that does not work now
    let now = b.now();
    own(b, |o| o.thrown = now);
    b.tap(button)?;
    b.wait(2.0)?;
    if press_trash(b)? {
        say!("[CLAN GAME]Challenge trashed");
        own(b, |o| o.thrown = 0.0);
    }
    Ok(())
}

fn throw_away_running(b: &Bot) -> Res<()> {
    let now = b.now();
    nothing_runs(b, Seen::Cooldown);
    // kept until the wait that follows was seen; nobody plays it until then
    own(b, |o| o.thrown = now);
    for attempt in 0..2 {
        b.tap(tiles::first_tile())?;
        b.wait(1.0)?;
        if press_trash(b)? {
            say!("[CLAN GAME]Challenge trashed");
            own(b, |o| o.thrown = 0.0);
            return Ok(());
        }
        if shown(b, 3.0)? != Some(Shown::Running) {
            break; // another window, or gone already: the next look tells
        }
        say!("[CLAN GAME]Trash did not take, {}", if attempt == 0 { "retrying once" } else { "trying again next time" });
    }
    Ok(())
}

/// In the open panel of the running challenge: Trash, then the Okay of its question. True only when the wait that
/// follows was seen.
fn press_trash(b: &Bot) -> Res<bool> {
    let Some(trash) = wait_button(b, "ui_trash", 3.0)? else {
        say!("[CLAN GAME]Trash button not found on the active challenge");
        return Ok(false);
    };
    b.tap(trash)?;
    b.wait(0.6)?;
    if let Some(okay) = wait_button(b, "ui_okay", 5.0)? {
        b.tap(okay)?;
        b.wait(0.6)?;
    }
    Ok(wait_button(b, "ui_cooldown", 5.0)?.is_some())
}

fn close(b: &Bot) -> Res<()> {
    b.tap(p::CLAN_GAMES_CLOSE)?;
    b.wait(0.5)?;
    if tiles::edges(&b.grab()?).is_empty() {
        return Ok(());
    }
    b.wait(0.7)?;
    if !tiles::edges(&b.grab()?).is_empty() {
        // that only closed the panel of a challenge
        b.tap(p::CLAN_GAMES_CLOSE)?;
        b.wait(0.5)?;
    }
    Ok(())
}

// ---- only play for Clan Games ----

#[derive(Clone, PartialEq, Debug)]
pub enum OnlyGate {
    /// go on to the attack
    Attack,
    /// not known yet: begin the round at home once more
    Again,
    Leave(Gate),
}

/// Accounts the bot plays in turn.
fn accounts(b: &Bot) -> Vec<String> {
    if !b.cfg().on("MULTI_VILLAGE_ENABLED") {
        return vec![];
    }
    let list = std::fs::read_to_string(core3::paths::data("profiles/active_profiles.json")).ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok());
    let on = list.as_ref().and_then(|v| v["profiles"].as_object());
    let have = core3::config::accounts();
    on.map(|m| m.iter().filter(|(k, v)| v.as_bool() == Some(true) && have.contains(k)).map(|(k, _)| k.clone()).collect()).unwrap_or_default()
}

/// With "Only play for Clan Games", after `run`: attack, look once more, or leave the village.
pub fn only_gate(b: &Bot) -> Res<OnlyGate> {
    let c = b.cfg();
    if !active(b) || !c.on("CG_ONLY") {
        return Ok(OnlyGate::Attack);
    }
    let seen = own(b, |o| o.seen);
    if seen == Seen::Running {
        own(b, |o| o.again = 0);
        return Ok(OnlyGate::Attack);
    }
    let attack_on = c.text("CG_WAITING") == "attack";
    if attack_on && !b.due(LOOK) {
        return Ok(OnlyGate::Attack); // between two looks
    }
    let me = b.account().unwrap_or_default();
    let all = accounts(b);
    if finished(b) || seen == Seen::NotOpen {
        b.kept(|a: &mut Accounts| a.done.insert(me.clone()));
        let why = if finished(b) { "you have the points you want" } else { "Clan Games are not running" };
        if b.kept(|a: &mut Accounts| all.iter().any(|n| !a.done.contains(n))) {
            say!("[CLAN GAME]Only Clan Games: {why}, switching to the next account");
            return Ok(OnlyGate::Leave(Gate::SwitchAccount));
        }
        say!("[CLAN GAME]Only Clan Games: {why}, nothing left to do");
        return Ok(OnlyGate::Leave(Gate::End(format!("Clan Games: {why}"))));
    }
    if seen == Seen::Unknown && b.due(LOOK) && own(b, |o| o.again < 2) {
        own(b, |o| o.again += 1);
        return Ok(OnlyGate::Again);
    }
    own(b, |o| o.again = 0);

    let (now, minutes) = (b.now(), look_minutes(&c));
    let mine = now + minutes as f64 * 60.0;
    let (other_ready, soonest) = b.kept(|a: &mut Accounts| {
        a.done.remove(&me);
        a.ready_at.insert(me.clone(), mine);
        let others: Vec<f64> = all.iter().filter(|n| **n != me && !a.done.contains(*n))
            .map(|n| a.ready_at.get(n).copied().unwrap_or(0.0)).collect();
        (others.iter().any(|t| *t <= now), others.into_iter().fold(mine, f64::min))
    });
    if other_ready {
        say!("[CLAN GAME]Only Clan Games: nothing to play here now, switching to the next account");
        return Ok(OnlyGate::Leave(Gate::SwitchAccount));
    }
    let why = match own(b, |o| o.why) {
        w if seen == Seen::Unknown && !w.is_empty() => format!("Clan Games: {w}"),
        _ => "No Clan Games challenge can be started now".into(),
    };
    if attack_on {
        b.later(LOOK, mine - now);
        say!("[CLAN GAME]{why}, attacking on. Next look in {minutes} min");
        return Ok(OnlyGate::Attack);
    }
    b.rest((soonest - now).max(60.0), &why)?;
    Ok(OnlyGate::Leave(Gate::Relaunch))
}

// ---- before and after the attack ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmyState {
    Ready,
    /// the army windows are closed again: go home and select the base army
    SelectArmyAgain,
}

/// With the army on the screen, before the last tap that starts the search: undo the last change of the army, then
/// make the one the running challenge needs, or ask the clan for the Super Troop.
pub fn before_attack(b: &Bot) -> Res<ArmyState> {
    let on = active(b);
    if !on {
        own(b, |o| (o.task, o.requested, o.edited, o.reselect) = (None, false, false, false));
    }
    if own(b, |o| o.undo.is_some() && !o.edited) {
        army::undo(b)?;
        b.wait(0.3)?;
    }
    let ready = match own(b, |o| o.task.clone()) {
        Some(Task::Edit(name)) => {
            army::edit(b, &name)?;
            !own(b, |o| o.reselect)
        }
        Some(Task::Super(name)) => army::request_super(b, &name)?,
        None => return Ok(ArmyState::Ready),
    };
    if ready {
        b.wait(0.4)?;
        return Ok(ArmyState::Ready);
    }
    say!("[ARMY]The army for the challenge did not work out, selecting the base army again");
    army::close_windows(b)?;
    Ok(ArmyState::SelectArmyAgain)
}

/// Every round in the home village, before an army is chosen. True when the base army must be selected again.
pub fn at_home(b: &Bot) -> Res<bool> {
    Ok(own(b, |o| {
        // still true here: the attack with the changed army gave no star or never took place
        let again = std::mem::take(&mut o.edited);
        std::mem::take(&mut o.reselect) || again
    }))
}

/// After every home village battle.
pub fn battle_done(b: &Bot, stars: usize) {
    let counted = own(b, |o| {
        let counted = stars >= 1 && o.edited;
        if counted {
            (o.edited, o.reselect, o.task) = (false, true, None);
        }
        counted
    });
    if counted {
        say!("[CLAN GAME]Attack with the challenge army done");
    }
}

/// The running challenge will change the army: it has to start from the base army.
pub fn pending_edit(b: &Bot) -> bool {
    let strategy = army::strategy(&b.cfg());
    active(b) && own(b, |o| match &o.task {
        Some(Task::Edit(name)) => o.in_army.as_ref() != Some(name) && !challenges::in_strategy(&strategy, name),
        _ => false,
    })
}

/// The clan request is used for a Super Troop challenge: leave out the usual request for troops.
pub fn uses_request(b: &Bot) -> bool {
    active(b) && own(b, |o| matches!(o.task, Some(Task::Super(_))))
}

/// For the dashboard.
#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub state: &'static str,
    /// the running challenge, when it asks something of the army
    pub challenge: Option<String>,
    pub points: Option<i64>,
    /// seconds since 1970, None when the bot looks every round
    pub next_look: Option<f64>,
}

pub fn status(b: &Bot) -> Option<Status> {
    if !active(b) {
        return None;
    }
    let (next, done) = (b.next_time(LOOK), finished(b));
    let now = b.now();
    Some(own(b, |o| Status {
        state: match o.seen {
            _ if done => "Finished",
            Seen::Unknown => "Not known yet",
            Seen::Running => "Playing a challenge",
            Seen::Cooldown => "Waiting for new challenges",
            Seen::NothingFits => "No challenge fits",
            Seen::Finished => "Finished",
            Seen::NotOpen => "Not running",
        },
        challenge: o.task.as_ref().map(|t| match t {
            Task::Edit(n) | Task::Super(n) => challenges::short(n),
        }),
        points: o.points,
        next_look: (next > now).then_some(next),
    }))
}
