//! "What broke?" after a game update: walk through the screens every attack needs, without attacking or changing
//! anything, and compare each button with its picture. The report is in the log and in logs/canary_report_<version>.txt.
use crate::{heal, save_json, stamp};
use core3::{paths, points as p, say, Area, Bot, Frame, Pt, Res, PACKAGE};
use serde_json::{json, Value};

const GOOD: f32 = 0.85;
/// The version can only change with an update, so asking now and then is enough.
const ASK_SECONDS: f64 = 1800.0;

pub fn game_version(b: &Bot) -> Option<String> {
    let out = b.dev.shell(&format!("dumpsys package {PACKAGE}"));
    let version = out.split_once("versionName=")?.1.split_whitespace().next()?;
    // it becomes part of a file name
    let safe: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || ".-_".contains(*c)).collect();
    (!safe.is_empty()).then_some(safe)
}

#[derive(Default)]
struct Report {
    lines: Vec<String>,
    failed: Vec<String>,
}

impl Report {
    /// Compare one button. Its place when it is all right.
    fn check(&mut self, b: &Bot, f: &Frame, key: &str, area: Option<Area>) -> Option<Pt> {
        let Some(mut hit) = b.vision.best(f, key, area) else {
            self.lines.push(format!("  - {key}: no picture loaded"));
            return None;
        };
        let mut note = "";
        if hit.score < GOOD && heal::can_heal(key) {
            if !b.cfg().on("SMART_SELF_HEAL") {
                note = " (self-healing can repair this one)";
            } else if heal::heal(b, f, key) {
                hit = b.vision.best(f, key, area).unwrap_or(hit);
                note = " (repaired by self-healing)";
            }
        }
        let good = hit.score >= GOOD;
        self.lines.push(format!("  {} {key}: {:.2}{note}", if good { "OK " } else { "BROKEN" }, hit.score));
        if !good {
            self.failed.push(key.into());
        }
        good.then(|| hit.centre())
    }
}

/// Walk through the screens. Gives the report and the pictures that failed (`home` when the village was not there).
pub fn run(b: &Bot) -> Res<(String, Vec<String>)> {
    let version = game_version(b).unwrap_or("unknown".into());
    let mut r = Report::default();
    r.lines.push(format!("Clash of Clans {version} - checked {}", stamp(b.now(), "%Y-%m-%d %H:%M")));
    let f = b.grab()?;
    if !b.vision.is_home(&f) {
        r.lines.push("Not on the home village: open your village (no windows) and run the check again.".into());
        return Ok((r.lines.join("\n"), vec!["home".into()]));
    }
    r.lines.push("Home village:".into());
    for key in ["attack_button", "build_button", "shop_button_home"] {
        r.check(b, &f, key, None);
    }
    b.tap(p::HOME_ATTACK_BUTTON)?;
    b.wait(2.0)?;
    r.lines.push("Battle menu:".into());
    if let Some(army) = r.check(b, &b.grab()?, "army_button", Some(p::HOME_BUTTONS_LEFT_REGION)) {
        b.tap(army)?;
        b.wait(2.5)?;
        let f = b.grab()?;
        r.lines.push("Army screen:".into());
        let list = r.check(b, &f, "army_dropdown", None);
        r.check(b, &f, "battle_button", None);
        if let Some(list) = list {
            b.tap(list)?;
            b.wait(1.5)?;
            let slots = b.vision.army_bars(&b.grab()?).len();
            r.lines.push("Saved armies list:".into());
            r.lines.push(format!("  {} army_bar: {slots} slot(s) found", if slots > 0 { "OK " } else { "BROKEN" }));
            if slots == 0 {
                r.failed.push("army_bar".into());
            }
            b.tap((1420, 330))?; // beside the list: closes it
            b.wait(0.8)?;
        }
        b.tap(p::HOME_ARMY_TAB_CLOSE)?;
        b.wait(1.0)?;
    }
    for _ in 0..2 {
        b.tap_away()?;
        b.wait(1.0)?;
        if b.is_home()? {
            break;
        }
    }
    r.lines.push(if r.failed.is_empty() {
        "Nothing broken: attacks should work.".into()
    } else {
        format!("{} picture(s) need attention: {}", r.failed.len(), r.failed.join(", "))
    });
    let text = r.lines.join("\n");
    if let Err(e) = paths::write_whole(&paths::data("logs").join(format!("canary_report_{version}.txt")), format!("{text}\n").as_bytes()) {
        say!("[UPDATE CHECK] The report could not be saved: {e}");
    }
    r.lines.iter().for_each(|l| say!("[UPDATE CHECK] {l}"));
    Ok((text, r.failed))
}

/// In the home village: walk once when the game has another version than at the last check.
pub(crate) fn check_version(b: &Bot) -> Res<()> {
    if !b.due("canary") {
        return Ok(());
    }
    b.later("canary", ASK_SECONDS);
    let file = paths::data("logs/canary.json");
    let old: Value = std::fs::read(&file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    let Some(version) = game_version(b).filter(|v| old["version"] != v.as_str()) else { return Ok(()) };
    say!("[UPDATE CHECK] Game version changed ({} -> {version}), checking the screens", old["version"].as_str().unwrap_or("first run"));
    let (_, failed) = run(b)?;
    if failed != ["home"] {
        save_json(&file, &json!({"version": version, "failed": failed, "checked": stamp(b.now(), "%Y-%m-%d %H:%M")}));
    }
    Ok(())
}
