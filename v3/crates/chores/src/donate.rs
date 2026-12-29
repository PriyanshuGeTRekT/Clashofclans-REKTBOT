//! Donate to clan requests: open the clan chat, press the green Donate buttons, give what the request names or what the
//! user listed. Also the donation-only mode, which keeps the chat open and answers at once.
use crate::look::{green_buttons, share};
use core3::{lost, say, Area, Bot, Config, Frame, Pt, Res};
use imgproc::{blobs, close, hsv, round_even, Img, Interp};

const CHAT: Pt = (85, 450);
const CHAT_CLOSE: Pt = (655, 410);
/// Where the chat's own button stands when the chat is open, with room around it.
const CHAT_MARK: Area = (540, 60, 800, 600);
const REQUESTS: Area = (0, 90, 610, 800);
/// The donation window below its title, and the rows of troops and spells in it.
const WINDOW: Area = (620, 170, 1480, 870);
const CARDS: Area = (620, 170, 1480, 740);
/// From a tap to the first look at what it did. A slow game gets a second look after the same time.
const LOOK: f64 = 0.25;
const MAX_REQUEST_TAPS: usize = 45;
const MAX_TAPS_PER_CARD: usize = 12;
const MAX_FILL_TAPS: usize = 40;

/// Donation-only mode: hand back to the farm loop this often, touch the chat this often so the game stays connected, and
/// leave a request alone this long when nothing could be given.
const SLICE: f64 = 600.0;
const KEEP_ALIVE: f64 = 45.0;
const LEAVE_ALONE: f64 = 20.0;

pub fn due(b: &Bot) -> bool {
    let cfg = b.cfg();
    cfg.on("DONATE_ENABLED") && has_something(&cfg) && b.due("donate")
}

fn has_something(cfg: &Config) -> bool {
    cfg.on("DONATE_REQUESTED") || !wanted(cfg).is_empty()
}

/// (picture, how many) of the user's list, for example "troop_edragon:2, spell_rage, troop_valkyrie:max".
/// None is as many as the request takes: castles differ in size, so a fixed number is too many for one and too few for another.
fn wanted(cfg: &Config) -> Vec<(String, Option<usize>)> {
    cfg.text("DONATE_TROOPS").split(',').map(str::trim).filter(|p| !p.is_empty()).map(|p| {
        let (key, n) = p.split_once(':').unwrap_or((p, ""));
        let n = n.trim().to_lowercase();
        let fill = ["max", "all", "fill", "full", "*"].contains(&n.as_str());
        (key.trim().to_string(), (!fill).then(|| n.parse::<i64>().unwrap_or(1).max(1) as usize))
    }).collect()
}

// ---- reading the chat and the donation window ----

pub fn chat_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "chat_window", 0.8, CHAT_MARK).is_some()
}

/// The green Donate buttons of the requests, top to bottom.
pub fn buttons(f: &Frame) -> Vec<Pt> {
    green_buttons(f, REQUESTS, [35, 120, 120], 110..=259, 38..=89)
}

/// Has this request a "Requested:" row? Then the window shows exactly those cards in colour.
pub fn names_what_it_wants(b: &Bot, f: &Frame, button: Pt) -> bool {
    let y = (button.1 - 230).max(0);
    b.vision.find(f, "donate_requested", 0.8, (0, y, 420, (button.1 - 110).max(y + 30))).is_some()
}

/// A large light panel, with the darkened chat left of it: other light windows reach further left.
pub fn window_open(f: &Frame) -> bool {
    share(&hsv(&f.crop((630, 180, 1470, 860))), |p| p[1] < 40 && p[2] > 170) > 0.35 && hsv(&f.crop((330, 200, 600, 800))).channel(2).mean() < 90.0
}

/// Middles of the cards shown in colour, row by row. Grey ones can't be given.
pub fn coloured_cards(f: &Frame) -> Vec<Pt> {
    let h = hsv(&f.crop(CARDS));
    let mask = Img { w: h.w, h: h.h, c: 1, d: h.d.chunks_exact(3).map(|p| if p[1] > 90 && p[2] > 90 { 255 } else { 0 }).collect() };
    let mut out = vec![];
    for g in blobs(&close(&mask, 5, 5), true).0 {
        let r = g.rect;
        if r.w < 70 || r.h < 90 || (g.area as f64) < 0.45 * (r.w * r.h) as f64 {
            continue;
        }
        // cards that touch
        let (columns, rows) = (round_even(r.w as f64 / 114.0).max(1), round_even(r.h as f64 / 143.0).max(1));
        if columns > 7 || rows > 3 {
            continue;
        }
        let middle = |start: i32, i: i64, size: i32, n: i64| (start as f64 + (i as f64 + 0.5) * size as f64 / n as f64) as i32;
        out.extend((0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)))
            .map(|(x, y)| (CARDS.0 + middle(r.x, x, r.w, columns), CARDS.1 + middle(r.y, y, r.h, rows))));
    }
    out.sort_by_key(|p| (round_even(p.1 as f64 / 60.0), p.0));
    out
}

/// Where the card of a troop or spell is in the window.
pub fn slot(b: &Bot, f: &Frame, key: &str) -> Option<Pt> {
    let tabs = b.vision.group("tabs");
    best_slot(f, &tabs.get(&key.to_lowercase())?.img)
}

fn best_slot(f: &Frame, card: &Img) -> Option<Pt> {
    crate::look::best_sized(f, card, (600, 60, 1600, 860), &[0.8, 0.9, 1.0, 1.1], Interp::Area).filter(|h| h.0.score > 0.72).map(|h| h.0.centre())
}

/// Did a tap on this card change the window anywhere but on the card itself: the counter, the row of donated troops?
/// The game also closes the window when the castle is full.
fn gave(before: &Frame, after: &Frame, card: Pt) -> bool {
    if !window_open(after) {
        return true;
    }
    let diff = before.grey().crop(WINDOW).absdiff(&after.grey().crop(WINDOW));
    let (cx, cy) = (card.0 - WINDOW.0, card.1 - WINDOW.1);
    let changed = diff.d.iter().enumerate().filter(|(i, &d)| {
        let (x, y) = ((i % diff.w) as i32, (i / diff.w) as i32);
        d > 35 && !((cx - 62..cx + 62).contains(&x) && (cy - 80..cy + 80).contains(&y))
    }).count();
    changed >= 12
}

// ---- giving ----

/// Tap one card until a tap gives nothing more. How many were given, and the last screen.
fn fill(b: &Bot, at: Pt, mut f: Frame) -> Res<(usize, Frame)> {
    let mut given = 0;
    while given < MAX_FILL_TAPS && window_open(&f) {
        b.tap(at)?;
        b.wait(LOOK)?;
        let mut now = b.grab()?;
        let mut ok = gave(&f, &now, at);
        if !ok {
            b.wait(LOOK)?;
            now = b.grab()?;
            ok = gave(&f, &now, at);
        }
        f = now;
        if !ok {
            break; // full, or this card can't be given
        }
        given += 1;
    }
    Ok((given, f))
}

/// Tap the coloured cards until none is left. How many were given.
fn give_requested(b: &Bot, mut f: Frame) -> Res<usize> {
    type Place = (i32, i32);
    let place = |c: Pt| -> Place { (c.0 / 40, c.1 / 40) };
    let mut taps: std::collections::HashMap<Place, usize> = Default::default();
    let mut done: Vec<Place> = vec![];
    let mut given = 0;
    for _ in 0..MAX_REQUEST_TAPS {
        if !window_open(&f) {
            break;
        }
        let next = |f: &Frame, done: &[Place]| coloured_cards(f).into_iter().find(|c| !done.contains(&place(*c)));
        let mut card = next(&f, &done);
        if card.is_none() {
            b.wait(LOOK)?; // a card can look grey for a moment after a tap
            f = b.grab()?;
            card = next(&f, &done);
        }
        let Some(card) = card else { break };
        let key = place(card);
        b.tap(card)?;
        b.wait(LOOK)?;
        let look = |now: &Frame| {
            let there = coloured_cards(now).into_iter().any(|c| place(c) == key);
            (there, !there || gave(&f, now, card))
        };
        let mut now = b.grab()?;
        let (there, mut changed) = look(&now);
        if !changed || !there {
            b.wait(LOOK)?; // a slow or half-drawn screen: look once more before deciding
            now = b.grab()?;
            changed = look(&now).1;
        }
        f = now;
        let n = taps.entry(key).or_default();
        *n += 1;
        given += changed as usize;
        if !changed || *n >= MAX_TAPS_PER_CARD {
            done.push(key);
        }
    }
    Ok(given)
}

/// The first donation windows are kept as pictures in the logs, for support.
#[derive(Default)]
struct Pictures(u32);

/// Open the window of one request, give, and close it. How many were given.
fn answer(b: &Bot, cfg: &Config, button: Pt) -> Res<usize> {
    b.tap(button)?;
    b.wait(0.2)?;
    if b.wait_until(1.4, 0.2, |_, f| Ok(window_open(f).then_some(())))?.is_some() {
        b.wait(0.25)?; // its opening animation
    }
    let window = b.grab()?;
    if b.kept(|p: &mut Pictures| {
        p.0 += 1;
        p.0 <= 5
    }) {
        b.save_picture(&window, "donate_window");
    }
    if !window_open(&window) {
        return Ok(0);
    }
    let mut given = 0;
    if cfg.on("DONATE_REQUESTED") && names_what_it_wants(b, &window, button) {
        given = give_requested(b, window)?;
        say!("[DONATE] Request names what it wants: {given} requested troop(s) / spell(s) given");
    } else {
        let list: Vec<_> = wanted(cfg).into_iter().filter_map(|(key, n)| Some((slot(b, &window, &key)?, key, n))).collect();
        let mut f = window;
        for (at, key, count) in list {
            if !window_open(&f) {
                break; // the castle is full: the game closed the window
            }
            if let Some(n) = count {
                for _ in 0..n {
                    b.tap(at)?;
                    b.wait(0.18)?;
                }
                given += n;
                say!("[DONATE] Donated {n} x {key}");
                f = b.grab()?;
            } else {
                let n;
                (n, f) = fill(b, at, f)?;
                given += n;
                say!("[DONATE] Donated {n} x {key} (as many as the request took)");
            }
        }
    }
    if window_open(&b.grab()?) {
        b.tap(button)?; // the same button closes it
        b.wait(0.8)?;
    }
    Ok(given)
}

fn count(b: &Bot, given: usize, new_request: bool) {
    if given > 0 {
        b.stat(|s| {
            s.troops_donated += given as u32;
            s.requests_answered += new_request as u32;
        });
    }
}

fn open_chat(b: &Bot) -> Res<bool> {
    for _ in 0..3 {
        if chat_open(b, &b.grab()?) {
            return Ok(true);
        }
        b.tap(CHAT)?;
        b.wait(1.5)?;
    }
    Ok(chat_open(b, &b.grab()?))
}

pub fn run(b: &Bot) -> Res<()> {
    let cfg = b.cfg();
    b.later("donate", cfg.num("DONATE_INTERVAL_MINUTES").max(1.0) * 60.0);
    if !open_chat(b)? {
        say!("[DONATE] The clan chat did not open");
        return Ok(());
    }
    let mut total = 0;
    let mut answered: Vec<i32> = vec![]; // a request seen again on the next pass counts once
    for _ in 0..3 {
        let requests = buttons(&b.grab()?);
        if requests.is_empty() {
            break;
        }
        for at in requests {
            let given = answer(b, &cfg, at)?;
            let new = !answered.contains(&(at.1 / 30));
            count(b, given, new);
            total += given;
            if given > 0 && new {
                answered.push(at.1 / 30);
            }
        }
        b.swipe((300, 650, 300, 250, 400))?;
        b.wait(0.8)?;
    }
    if total > 0 {
        say!("[DONATE] {total} troop(s) / spell(s) donated");
    }
    b.tap(CHAT_CLOSE)?;
    b.wait(1.0)
}

/// Donation-only mode, about ten minutes of it. The chat stays open.
pub fn run_only(b: &Bot) -> Res<()> {
    let cfg = b.cfg();
    if !has_something(&cfg) {
        #[derive(Default)]
        struct Told(bool);
        if !b.kept(|t: &mut Told| std::mem::replace(&mut t.0, true)) {
            say!("[DONATE] Donation-only mode is on but \"What to donate\" is empty: nothing to give. \
                  Fill it in on the Clan & Events page (for example troop_dragon:1, spell_rage:1)");
        }
        return b.wait(5.0);
    }
    if !open_chat(b)? {
        return lost("the clan chat did not open");
    }
    let every = cfg.num("DONATE_ONLY_POLL_SECONDS").max(0.5);
    say!("[DONATE] Watching the clan chat for requests (every {every} s)");
    let end = b.now() + SLICE;
    let (mut touch, mut leave_until, mut total) = (b.now() + KEEP_ALIVE, 0.0, 0);
    while b.now() < end {
        b.pause_point()?;
        let f = b.grab()?;
        if !chat_open(b, &f) {
            // something closed the chat
            if b.vision.is_home(&f) && open_chat(b)? {
                continue;
            }
            return lost("the clan chat is gone");
        }
        let requests = if b.now() >= leave_until { buttons(&f) } else { vec![] };
        if !requests.is_empty() {
            let mut given = 0;
            for at in requests {
                let n = answer(b, &cfg, at)?;
                count(b, n, true);
                given += n;
            }
            if given > 0 {
                total += given;
                say!("[DONATE] Request answered: {given} troop(s) / spell(s) donated");
            } else {
                leave_until = b.now() + LEAVE_ALONE; // nothing of ours fits: don't hammer it
            }
            touch = b.now() + KEEP_ALIVE;
        } else if b.now() >= touch {
            b.swipe((300, 650, 300, 250, 300))?; // stay at the newest messages
            touch = b.now() + KEEP_ALIVE;
            b.wait(0.5)?;
        } else {
            b.wait(every)?;
        }
    }
    if total > 0 {
        say!("[DONATE] {total} donated in this stretch");
    }
    Ok(())
}
