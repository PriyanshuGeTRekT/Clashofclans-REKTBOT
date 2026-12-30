//! The window that opens for one upgrade: is it for sale, which button pays with gold, elixir, dark elixir or ores.
use crate::reading::{self, is_red, lines, share, Loot};
use core3::{say, Area, Bot, Frame, Pt, Res};
use imgproc::{blobs, close as fill_gaps, hsv, in_range, scale, Interp};
use regex_lite::Regex;
use std::sync::OnceLock;

/// The X of the windows at home is near (1413, 70), on the Builder Base near (1300, 35).
const CLOSE_AREA: Area = (1240, 0, 1480, 130);
const TITLE: Area = (300, 20, 1300, 200);

pub fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "upgrade_window_close", 0.55, CLOSE_AREA).is_some()
}

pub fn close(b: &Bot) -> Res<()> {
    for _ in 0..2 {
        let Some(at) = b.find("upgrade_window_close", 0.55, CLOSE_AREA)? else { break };
        b.tap(at)?;
        b.wait(0.8)?;
    }
    Ok(())
}

pub fn title(f: &Frame) -> String {
    reading::words(f, TITLE, 6)
}

fn is_green(f: &Frame, a: Area) -> bool {
    share(&hsv(&f.crop(a)), |p| (35..=85).contains(&p[0]) && p[1] >= 90) >= 0.35
}

/// Where to tap to pay for the upgrade, None when it can't be paid. Only ever the green button with a price: the grey
/// one next to it spends a magic item.
pub fn confirm_button(b: &Bot, f: &Frame) -> Option<Pt> {
    if let Some(label) = b.vision.get("upgrade_confirm_label") {
        for h in f.all(&label.img, (950, 700, 1460, 860), 0.7, 60, 20).iter().take(3) {
            let (x, y) = h.centre();
            if is_green(f, (x - 110, y - 15, x + 110, y + 50)) {
                return (!is_red(f, (x - 110, y + 10, x + 110, y + 50))).then_some((x, y + 20));
            }
        }
        // crafted defenses list their parts, the button of the chosen one sits in the middle, three quarters the size
        let small = scale(&label.img, 0.75, 0.75, Interp::Area);
        if let Some(h) = f.best(&small, (750, 140, 1460, 860)).filter(|h| h.score >= 0.7) {
            let (x, y) = h.centre();
            if is_green(f, (x - 80, y - 12, x + 80, y + 38)) && !is_red(f, (x - 80, y + 8, x + 80, y + 38)) {
                return Some((x, y + 15));
            }
        }
    }
    price_button(f)
}

/// What the Confirm button takes: the icon at its right end.
pub fn pays_with(f: &Frame, confirm: Pt) -> Option<Loot> {
    reading::icon(f, (confirm.0 + 62, confirm.1 + 2, confirm.0 + 124, confirm.1 + 54), 150, false)
}

/// The windows of the Builder Base have no word on the button: a solid green one with white digits and the icon of gold
/// or elixir. Grass and buttons like "Select" have no such icon, a price in gems neither.
fn price_button(f: &Frame) -> Option<Pt> {
    let a: Area = (100, 330, 1500, 900);
    let all = hsv(&f.crop(a));
    let mask = fill_gaps(&in_range(&all, &[35, 110, 110], &[85, 255, 255]), 11, 11);
    let best = blobs(&mask, true).0.into_iter().filter(|b| {
        let r = b.rect;
        if !((120..=520).contains(&r.w) && (45..=140).contains(&r.h) && b.area as f64 >= 0.45 * (r.w * r.h) as f64) {
            return false;
        }
        let part = all.crop_rect(r);
        share(&part, |p| p[1] < 50 && p[2] > 215) >= 0.03
            && share(&part, |p| ((125..=165).contains(&p[0]) && p[1] > 80 && p[2] > 80) || ((18..=32).contains(&p[0]) && p[1] > 150 && p[2] > 170)) >= 0.015
    }).max_by_key(|b| b.area)?.rect;
    let (left, top) = (a.0 + best.x, a.1 + best.y);
    // the edges of the gold bar at the right end are orange-red: only the digits tell whether it can be paid
    let digits = (left + 6, top, left + best.w * 68 / 100, top + best.h);
    (!is_red(f, digits)).then_some((left + best.w / 2, top + best.h / 2))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Available,
    Running,
    Done,
    Blocked,
    Unknown,
}

/// What the text of an upgrade window says.
#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub state: State,
    pub detail: String,
    /// (name, level it goes to), when the heading holds both
    pub goal: Option<(String, i64)>,
}

pub fn parse_status(text: &str) -> Status {
    static R: OnceLock<[Regex; 6]> = OnceLock::new();
    let [done, running, running_any, locked, offer, goal] = R.get_or_init(|| [
        r"(?i).{1,80}?\bupgraded\s+to\s+level\s*\d+\b",
        r"(?i)\bupgrading\b",
        r"(?i)\bfinish\s+now\b|\bcancel upgrade\b",
        r"(?i)\blocked\b|\brequired\b|not enough|insufficient",
        r"(?i)\bupgrade\b|\bconfirm\b",
        r"(?i)^(.*?)\s+level\s*(\d+)\b",
    ].map(|p| Regex::new(p).expect("fixed pattern")));
    let lines: Vec<String> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    let flat = lines.join(" ");
    let title = lines.first().cloned().unwrap_or_default();
    let say = |state, detail: &str| Status { state, detail: detail.into(), goal: None };
    // the message of success is surer than the button below it
    if let Some(m) = done.find(&flat) {
        return say(State::Done, m.as_str());
    }
    if running.is_match(&title) || running_any.is_match(&flat) {
        return say(State::Running, if title.is_empty() { "Finish Now is visible" } else { &title });
    }
    if let Some(l) = lines.iter().find(|l| locked.is_match(l)) {
        return say(State::Blocked, l);
    }
    if offer.is_match(&flat) {
        let goal = goal.captures(&title).and_then(|c| Some((c[1].trim().to_lowercase(), c[2].parse().ok()?)));
        return Status { goal, ..say(State::Available, &title) };
    }
    say(State::Unknown, if title.is_empty() { "No readable upgrade text" } else { &title })
}

pub fn status(f: &Frame) -> Status {
    let read = |a: Area, psm: u32, how: Interp| {
        let img = f.crop(a);
        lines(&scale(&img, 2.0, 2.0, how), psm).into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")
    };
    // heading and message first, then the crowded panel
    let heading = read((250, 32, 1300, 88), 7, Interp::Linear);
    let short = parse_status(&format!("{heading}\n{}", read((300, 585, 1350, 650), 7, Interp::Linear)));
    if matches!(short.state, State::Done | State::Running | State::Blocked) {
        return short;
    }
    parse_status(&format!("{heading}\n{}", read((180, 30, 1500, 870), 11, Interp::Cubic)))
}

impl Status {
    /// Did the upgrade start between these two looks?
    pub fn shows_start_after(&self, before: &Status) -> bool {
        matches!(self.state, State::Done | State::Running)
            || matches!((&before.goal, &self.goal), (Some((a, n)), Some((b, m))) if a == b && !a.is_empty() && *m == n + 1)
    }
}

/// Close whatever window is open and say so.
pub fn leave(b: &Bot, why: &str) -> Res<()> {
    say!("[UPGRADE] {why}");
    close(b)
}
