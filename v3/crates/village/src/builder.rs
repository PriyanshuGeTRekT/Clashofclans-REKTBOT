//! The Builder Base: over by boat, collect and upgrade, battles, back by boat.
use crate::reading::{lines, Line};
use crate::rotation::Rotation;
use crate::{battle, cart, upgrades, walls};
use core3::{lost, paths, say, zoom, Area, Bot, Frame, Pt, Res};
use serde_json::{json, Map, Value};

pub(crate) const COUNTDOWN: Area = (650, 10, 950, 55);
const NO_BOAT_WAIT: f64 = 6.0 * 3600.0;
const FILE: &str = "logs/bb_state.json";
const SCALES: [f64; 9] = [1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 1.1, 1.2];

type Drag = (i32, i32, i32, i32, i32);
/// At home the boat can lie below the lower left corner of the view.
const HOME_DRAGS: [Drag; 2] = [(400, 450, 800, 150, 500); 2];
const BASE_DRAGS: [Drag; 2] = [(1000, 350, 750, 600, 500), (600, 600, 1100, 250, 500)];
/// Buttons at home that look a little like the boat's badge.
const HOME_HUD: [Area; 6] = [(0, 0, 400, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900), (340, 780, 820, 900), (1270, 380, 1600, 900)];

/// How a visit ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Visit {
    Played,
    /// no boat: still in the home village
    Skipped,
    /// taking turns: the storages of the Builder Base are full
    Full,
}

pub(crate) fn status(b: &Bot, text: &str) {
    b.stat(|s| s.builder.status = text.into());
}

/// Amounts for the dashboard, only on the village itself. An unread counter is nothing, not an empty storage.
fn note_loot(b: &Bot, f: &Frame) {
    let (gold, elixir) = b.vision.read_loot(f);
    let real = |n: i64| (n > 0 && n <= 100_000_000).then_some(n);
    let now = b.now();
    b.stat(|s| {
        (s.builder.gold, s.builder.elixir) = (real(gold), real(elixir));
        s.builder.resources_at = s.builder.gold.or(s.builder.elixir).map(|_| now);
    });
}

// ---- when ----

#[derive(Default)]
struct Visits(Option<Map<String, Value>>);

/// The time of the next visit survives a restart of the bot.
fn visits<R>(b: &Bot, f: impl FnOnce(&mut Map<String, Value>) -> R) -> R {
    b.kept::<Visits, _>(|v| f(v.0.get_or_insert_with(saved_visits)))
}

fn saved_visits() -> Map<String, Value> {
    std::fs::read_to_string(paths::data(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// When this account goes to the Builder Base next (seconds since 1970, 0: at once).
pub fn next_visit(b: &Bot) -> f64 {
    let account = b.account();
    visits(b, |v| match &account {
        Some(name) => v.get("accounts").and_then(|a| a[name.as_str()].as_f64()),
        None => v.get("next_visit").and_then(Value::as_f64),
    }).unwrap_or(0.0)
}

fn visit_again(b: &Bot, seconds: f64) {
    let (account, at) = (b.account(), b.now() + seconds);
    let text = visits(b, |v| {
        *v = saved_visits(); // another bot may have added its accounts
        v.entry("next_visit").or_insert(json!(0.0));
        match account {
            None => v["next_visit"] = json!(at),
            Some(name) => match v.entry("accounts").or_insert(json!({})) {
                Value::Object(all) => { all.insert(name, json!(at)); }
                other => *other = json!({ name: at }),
            },
        }
        Value::Object(v.clone()).to_string()
    });
    if let Err(e) = paths::write_whole(&paths::data(FILE), text.as_bytes()) {
        say!("[BB] The time of the next visit could not be saved: {e}");
    }
}

pub fn due(b: &Bot) -> bool {
    b.cfg().on("BB_ATTACKS_ENABLED") && b.now() >= next_visit(b)
}

// ---- where ----

/// Is this the village of the Builder Base?
pub fn on_it(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "bb_battle_axes", 0.8, (0, 700, 220, 900)).is_some()
}

pub(crate) fn close_bonus(b: &Bot, f: &Frame) -> Res<()> {
    if b.vision.find(f, "bb_star_bonus_title", 0.8, (600, 130, 1000, 230)).is_some() {
        say!("[BB] Star Bonus collected");
        b.tap(b.vision.find(f, "bb_okay", 0.8, (650, 640, 950, 760)).unwrap_or((800, 700)))?;
        b.wait(2.0)?;
    }
    Ok(())
}

/// Windows of the Builder Base (Start Attack, shop) that hide the boat.
fn close_windows(b: &Bot) -> Res<()> {
    for _ in 0..3 {
        let f = b.grab()?;
        let Some(at) = b.vision.find(&f, "bb_dialog_close", 0.85, None) else { break };
        b.tap(at)?;
        b.wait(1.0)?;
    }
    Ok(())
}

/// Zoomed out, dragged to the lower right limit of the map and then down once: the island lies in the middle, the boat
/// at the top right, the cart at the top. No drag may begin on a counter, the game ignores those.
pub(crate) fn put_camera(b: &Bot) -> Res<()> {
    zoom::out(b)?;
    b.wait(0.5)?;
    for drag in [(1100, 650, 400, 200, 350); 4].into_iter().chain([(800, 250, 800, 500, 350)]) {
        b.swipe(drag)?;
        b.wait(0.6)?;
    }
    Ok(())
}

/// The size of the boat depends on the zoom, so it is looked for at several.
fn find_boat(b: &Bot, keys: &[&str], drags: &[Drag], hud: &[Area]) -> Res<Option<Pt>> {
    for drag in std::iter::once(None).chain(drags.iter().map(Some)) {
        if let Some(d) = drag {
            b.swipe(*d)?;
            b.wait(1.0)?;
        }
        let mut img = b.grab()?.img.clone();
        for &(x1, y1, x2, y2) in hud {
            for y in y1 as usize..(y2 as usize).min(img.h) {
                let row = y * img.w * 3;
                img.d[row + x1 as usize * 3..row + (x2 as usize).min(img.w) * 3].fill(0);
            }
        }
        let f = Frame::new(img);
        if let Some(at) = keys.iter().find_map(|k| b.vision.find_scaled(&f, k, f.whole(), 0.72, &SCALES)) {
            return Ok(Some(at));
        }
    }
    b.save_picture(&b.grab()?, "bb_no_boat");
    Ok(None)
}

fn go_there(b: &Bot) -> Res<bool> {
    if on_it(b, &b.grab()?) {
        return Ok(true);
    }
    zoom::out(b)?;
    b.wait(0.5)?;
    let Some(boat) = find_boat(b, &["bb_boat_home"], &HOME_DRAGS, &HOME_HUD)? else {
        say!("[BB] Boat not found on the home village");
        return Ok(false);
    };
    b.tap(boat)?;
    let there = b.wait_until(15.0, 1.0, |b, f| Ok(on_it(b, f).then_some(())))?.is_some();
    if there {
        zoom::reset_world(b);
    }
    Ok(there)
}

/// Back to the home village; the bot is lost when there is no way. Does nothing when it is there already.
pub fn go_home(b: &Bot) -> Res<()> {
    // the home village shares some buttons with this one, so ask for this one first
    let at_home = |b: &Bot, f: &Frame| !on_it(b, f) && b.vision.is_home(f);
    close_bonus(b, &b.grab()?)?;
    let f = b.grab()?;
    if at_home(b, &f) {
        return Ok(());
    }
    if !on_it(b, &f) {
        return lost("[BB] Neither on the Builder Base nor at home");
    }
    close_windows(b)?;
    b.tap_away()?; // the bar of a selected building can cover the boat
    b.wait(0.5)?;
    put_camera(b)?;
    let Some(boat) = find_boat(b, &["bb_home", "bb_boat_bb"], &BASE_DRAGS, &[])? else {
        return lost("[BB] Boat not found on the Builder Base");
    };
    b.tap(boat)?;
    zoom::reset_world(b);
    match b.wait_until(15.0, 1.0, |b, f| Ok(at_home(b, f).then_some(())))? {
        Some(()) => Ok(()),
        None => lost("[BB] The boat did not go home"),
    }
}

// ---- what ----

/// Only a button that says it is free, under the selected Clock Tower. Places are those of the strip from y = 540 down.
pub fn free_boost(found: &[Line]) -> Option<Pt> {
    let sure: Vec<(String, Pt)> = found.iter().filter(|l| l.conf >= 65.0).map(|l| (l.text.trim().to_lowercase(), l.centre())).collect();
    let tower = sure.iter().any(|(t, p)| (t == "clock tower" || t.starts_with("clock tower (level ")) && (560..=1040).contains(&p.0) && p.1 < 195);
    let mut free = sure.iter().filter(|(t, p)| (t == "free boost" || t == "boost for free") && p.0 > 300 && p.0 < 1300 && (195..=335).contains(&p.1));
    match (tower, free.next(), free.next()) {
        (true, Some((_, p)), None) => Some((p.0, p.1 + 540)),
        _ => None,
    }
}

fn boost_clock(b: &Bot) -> Res<()> {
    let Some(icon) = b.find("bb_clock_tower_ready", 0.93, (180, 100, 1400, 720))? else { return Ok(()) };
    b.tap(icon)?;
    b.wait(1.0)?;
    let before = b.grab()?;
    let free = free_boost(&lines(&before.crop((0, 540, 1600, 900)), 11));
    // reading takes a moment: is the button still the same?
    let still = |at: Pt| -> Res<bool> { Ok(crate::reading::differs(&before, &b.grab()?, (at.0 - 60, at.1 - 20, at.0 + 60, at.1 + 20)) < 5.0) };
    match free {
        Some(at) if still(at)? => {
            b.tap(at)?;
            say!("[BB] Tapped Free Boost on the Clock Tower");
            b.wait(1.0)?;
        }
        _ => say!("[BB] Free Clock Tower boost skipped: no button that says it is free"),
    }
    // a second offer is never answered
    close_windows(b)?;
    b.tap_away()?;
    b.wait(0.4)
}

fn chores(b: &Bot) -> Res<()> {
    let cfg = b.cfg();
    close_windows(b)?;
    let f = b.grab()?;
    close_bonus(b, &f)?;
    note_loot(b, &b.grab()?);
    if cfg.on("BB_FREE_CLOCK_BOOST") {
        boost_clock(b)?;
    }
    if cfg.on("COLLECT_RESOURCES") {
        cart::collect(b)?;
    }
    let started = upgrades::run_builder_base(b)?;
    walls::run_builder_base(b)?;
    if started > 0 {
        say!("[UPGRADE] Builder Base: {started} upgrade(s) started");
    }
    Ok(())
}

/// One battle and back on the village.
fn battle(b: &Bot, number: i64, total: Option<i64>, count: bool) -> Res<()> {
    battle::fight(b)?;
    b.stat(|s| {
        s.builder.attacks += 1;
        s.builder.status = "Battle finished".into();
        s.attacks += count as u32;
    });
    let progress = total.map_or(number.to_string(), |t| format!("{number}/{t}"));
    b.brain().event(b, "bb_battle", &format!("Builder Base battle {progress} done."), json!({"number": number, "total": total}), None);
    // the Star Bonus can come late, over the village
    let back = b.wait_until(20.0, 1.0, |b, f| {
        close_bonus(b, f)?;
        Ok(on_it(b, f).then_some(()))
    })?;
    if back.is_none() {
        return lost("[BB] Not back on the Builder Base after the battle");
    }
    status(b, "Between battles");
    note_loot(b, &b.grab()?);
    Ok(())
}

fn cart_between(b: &Bot, played: i64) -> Res<()> {
    let cfg = b.cfg();
    let every = cfg.int("BB_CART_EVERY");
    if every > 0 && played % every == 0 && cfg.on("COLLECT_RESOURCES") { cart::collect_cart(b) } else { Ok(()) }
}

fn after(b: &Bot, end: &str) -> Res<()> {
    if b.cfg().on("COLLECT_RESOURCES") {
        close_windows(b)?;
        zoom::out(b)?;
        b.wait(0.5)?;
        cart::collect(b)?;
        cart::collect_cart(b)?;
    }
    note_loot(b, &b.grab()?);
    status(b, end);
    Ok(())
}

fn battles_per_visit(b: &Bot) -> i64 {
    match b.cfg().int("BB_ATTACKS_PER_VISIT") {
        n if n > 0 => n,
        _ => 3,
    }
}

/// A visit, from the home village and back to it. With `rotation` the time and full storages end it, not the number of
/// battles.
pub fn run(b: &Bot, mut rotation: Option<&mut Rotation>) -> Res<Visit> {
    #[derive(Default)]
    struct NoBoat(u32);
    const NO_BOAT: &str = "no boat";
    if !b.due(NO_BOAT) {
        return Ok(Visit::Skipped); // full storages ask for a visit at any time
    }
    visit_again(b, 60.0 * b.cfg().num("BB_INTERVAL_MINUTES").max(1.0));
    if !go_there(b)? {
        let times = b.kept_own::<NoBoat, _>(|n| { n.0 += 1; n.0 });
        if times >= 2 {
            visit_again(b, NO_BOAT_WAIT);
            b.later(NO_BOAT, NO_BOAT_WAIT);
            say!("[BB] The boat was not found {times} times, next try in 6 h. The Builder Base opens at Town Hall 4");
        }
        return Ok(Visit::Skipped);
    }
    b.kept_own::<NoBoat, _>(|n| n.0 = 0);
    if let Some(r) = rotation.as_deref_mut() {
        r.start_builder(b);
    }
    chores(b)?;
    let (most, mut played, mut end) = (battles_per_visit(b), 0, Visit::Played);
    loop {
        match rotation.as_deref() {
            Some(r) => {
                b.pause_point()?;
                if r.builder_due(b) || r.must_leave(b) {
                    break;
                }
                if r.builder_full(b, &b.grab()?) {
                    end = Visit::Full;
                    break;
                }
            }
            None if played >= most => break,
            None => {}
        }
        played += 1;
        let total = rotation.is_none().then_some(most);
        say!("[BB] Builder Base battle {}", total.map_or(played.to_string(), |t| format!("{played}/{t}")));
        battle(b, played, total, rotation.is_some())?;
        if rotation.is_some() || played < most {
            cart_between(b, played)?;
        }
    }
    after(b, "Visit finished")?;
    go_home(b)?;
    Ok(end)
}

/// Builder Base only: some battles, then the farm loop looks at its schedule and calls it again. It stays there.
pub fn run_only(b: &Bot) -> Res<()> {
    if !go_there(b)? {
        return b.wait(5.0); // the farm loop comes right back
    }
    chores(b)?;
    let most = battles_per_visit(b);
    for n in 1..=most {
        say!("[BB] Builder Base only: battle {n}/{most}");
        battle(b, n, Some(most), true)?;
        if n < most {
            cart_between(b, n)?;
        }
    }
    after(b, "Between battles")
}
