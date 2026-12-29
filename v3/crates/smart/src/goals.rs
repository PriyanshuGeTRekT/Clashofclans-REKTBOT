//! Goals in plain words become settings, by rules: "save 5k dark, stop after 3 hours, only play at night, don't upgrade
//! walls". Nothing is applied here: the app shows the list first. Connections, accounts, tokens and passwords are never
//! touched from a goal.
use core3::{config, Config};
use regex_lite::{Captures, Regex};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    pub value: Value,
    /// the words it came from
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal {
    /// for the user: what was understood and what was not
    pub summary: String,
    /// settings that would really change
    pub changes: Vec<Change>,
    /// false when nothing in the text was understood
    pub understood: bool,
}

const PROTECTED: [&str; 11] = ["EMULATOR_", "SMART_TELEGRAM_", "SMART_DISCORD_", "SMART_WEB_", "SMART_FARM_", "SMART_GOAL", "MULTI_VILLAGE_ENABLED",
    "START_PROFILE", "VILLAGE_COUNT", "TEMPLATES_DIR", "PROFILE_MATCH_THRESHOLD"];

/// Words that switch something on, or off after a "no" or "don't".
const SWITCHES: [(&str, &str); 16] = [
    (r"\bwalls?\b", "UPGRADE_WALLS"),
    (r"\b(lab|laboratory|research)\b", "AUTO_UPGRADE_LAB"),
    (r"\bpets?\b", "AUTO_UPGRADE_PETS"),
    (r"\bequipment\b", "AUTO_UPGRADE_EQUIPMENT"),
    (r"\bcollect", "COLLECT_RESOURCES"),
    (r"\bobstacles?\b", "REMOVE_OBSTACLES"),
    (r"\brewards?\b", "CLAIM_EVENT_REWARDS"),
    (r"\bdonat", "DONATE_ENABLED"),
    (r"\brequest", "REQUEST_DONATIONS"),
    (r"\bclan games\b", "CLAN_GAMES"),
    (r"\bcapital\b", "CAPITAL_RAIDS_ENABLED"),
    (r"\bbuilder base\b", "BB_ATTACKS_ENABLED"),
    (r"\b(loot ?max|50 ?%|(fast|quick) attacks?)", "LOOTMAX_ENABLED"),
    (r"\bxp\b", "XP_FARMING"),
    (r"\bbreaks?\b", "SCHED_BREAKS_ENABLED"),
    (r"\breplay\b", "SMART_REPLAY"),
];

/// Settings that prevent something: "don't waste loot" and "no idle builders" ask for them, only "turn off" does not.
const GUARDS: [(&str, &str); 3] = [
    (r"\b(full|wast\w+|overflow)\b", "SMART_SPEND_AWARE"),
    (r"\b(idle|free builders?)\b", "SMART_NEVER_IDLE"),
    (WAR_HEROES, "SMART_WAR_AWARE_HEROES"),
];
const WAR_HEROES: &str = r"\bwar\b.*\bhero|\bhero\w*\b.*\bwar\b";
const NUMBER: &str = r"(\d+(?:\.\d+)?)\s*(?:(k|m|thousand|million)\b)?";
const TIMES: &str = r"(hours?|hrs?|h\b|attacks?|raids?)";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("pattern")
}

fn has(p: &str, text: &str) -> bool {
    re(p).is_match(text)
}

fn number(m: &Captures) -> f64 {
    let unit = match m.get(2).map_or("", |u| u.as_str()) {
        "k" | "thousand" => 1e3,
        "m" | "million" => 1e6,
        _ => 1.0,
    };
    m[1].parse::<f64>().unwrap_or(0.0) * unit
}

/// One wish per part. Commas and dots inside a number don't end a part: "5,000 dark", "1,5m gold".
fn parts(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace('\u{2019}', "'");
    let text = re(r"(\d),(\d{3})\b").replace_all(&text, "$1$2");
    let text = re(r"(\d),(\d)").replace_all(&text, "$1.$2");
    let text = re(r"\b(but|and then)\b").replace_all(&text, ";");
    // "between 8 and 22" stays together
    let text = re(r"\band\b( \d)?").replace_all(&text, |m: &Captures| m.get(1).map_or(";".into(), |n| format!("and{}", n.as_str())));
    let c: Vec<char> = text.chars().collect();
    let digit = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(char::is_ascii_digit);
    let (mut out, mut part) = (vec![], String::new());
    for (i, &ch) in c.iter().enumerate() {
        if ",;\n".contains(ch) || (ch == '.' && !(digit(i.checked_sub(1)) && digit(Some(i + 1)))) {
            out.push(std::mem::take(&mut part));
        } else {
            part.push(ch);
        }
    }
    out.push(part);
    out.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn play_hours(part: &str) -> Option<(i64, i64)> {
    if has(r"\b(at night|nights?|overnight|while i sleep)\b", part) {
        return Some((22, 7));
    }
    if has(r"\b(day ?time|during the day)\b", part) {
        return Some((8, 22));
    }
    if !has(r"\b(play|hours?|only|between|from|run|farm)\b", part) {
        return None;
    }
    let pattern = re(r"\b(\d{1,2})\s*(am|pm)?\s*(?:to|and|-|until|till)\s*(\d{1,2})\s*(am|pm)?\b");
    let m = pattern.captures(part)?;
    let hour = |n: usize, half: usize| {
        let h = m[n].parse::<i64>().unwrap_or(0) % 24;
        match m.get(half).map(|x| x.as_str()) {
            Some("pm") if h < 12 => h + 12,
            Some("am") if h == 12 => 0,
            _ => h,
        }
    };
    Some((hour(1, 2), hour(3, 4)))
}

/// Upgrading buildings, as opposed to walls, the lab, the Builder Base or free builders.
fn upgrades_buildings(part: &str) -> bool {
    re(r"\b(upgrad\w*|build(ings?)?)\b").find_iter(part).any(|m| !has(r"\b(walls?|lab|laboratory|research|pets?|equipment)\b", &part[m.end()..]))
        && !has(WAR_HEROES, part)
}

/// What one part asks for: (setting, value, why).
fn wishes(part: &str) -> Vec<(&'static str, Value, String)> {
    let quoted = format!("\"{part}\"");
    let mut out: Vec<(&'static str, Value, String)> = vec![];
    let mut rest = part.to_string();
    let end = re(&format!(r"\b(?:stop|quit|end|finish)\w*\s+(?:after|in)\s+{NUMBER}\s*{TIMES}")).captures(part)
        .or_else(|| re(&format!(r"\bfor\s+{NUMBER}\s*{TIMES}")).captures(part));
    if let Some(m) = &end {
        let attacks = m[3].starts_with(['a', 'r']);
        out.push(("END_CONDITIONS_ENABLED", true.into(), "you gave a stopping point".into()));
        out.push((if attacks { "END_AFTER_ATTACKS" } else { "END_AFTER_HOURS" }, number(m).ceil().into(), quoted.clone()));
        rest = part.replacen(&m[0], " ", 1); // its "stop" says nothing about the rest
    } else {
        for (word, key) in [("dark", "ATTACK_MIN_DARK"), ("gold", "ATTACK_MIN_GOLD"), ("elixir", "ATTACK_MIN_ELIXIR")] {
            if word == "elixir" && part.contains("dark") {
                continue;
            }
            let amount = re(&format!(r"{NUMBER}\s*(?:of\s+)?{word}")).captures(part).or_else(|| re(&format!(r"{word}\D{{0,25}}?{NUMBER}")).captures(part));
            if let Some(m) = amount {
                out.push((key, number(&m).into(), quoted.clone()));
            } else if word == "dark" && has(r"\b(save|need|want|farm|more|get)\b.*\bdark\b", part) {
                out.push((key, 3000.into(), "bases with dark elixir are preferred (3,000 or more)".into()));
            }
        }
        if let Some((start, end)) = play_hours(part).filter(|_| out.is_empty()) {
            out.push(("SCHED_ACTIVE_HOURS_ENABLED", true.into(), quoted.clone()));
            out.push(("SCHED_START_HOUR", start.into(), "start hour".into()));
            out.push(("SCHED_END_HOUR", end.into(), "end hour".into()));
        }
    }
    let turned_off = has(r"\b(disable|turn off|switch off)\b", &rest);
    let refused = turned_off || has(r"\b(don't|dont|do not|no|not|without|stop|never)\b", &rest);
    let mut switch = |key, on: bool| out.push((key, on.into(), quoted.clone()));
    if upgrades_buildings(&rest) {
        switch("AUTO_UPGRADE_BUILDINGS", !refused);
    }
    SWITCHES.iter().filter(|s| has(s.0, &rest)).for_each(|s| switch(s.1, !refused));
    GUARDS.iter().filter(|s| has(s.0, &rest)).for_each(|s| switch(s.1, !turned_off));
    out
}

/// The value as the setting takes it: right kind, inside its limits. None for settings a goal must not touch.
fn fit(key: &str, v: Value) -> Option<Value> {
    if PROTECTED.iter().any(|p| key.starts_with(p)) {
        return None;
    }
    let s = config::setting(key)?;
    let kind = s["kind"].as_str()?;
    if kind != "int" && kind != "float" {
        return Some(v);
    }
    let n = v.as_f64()?.max(s["min"].as_f64().unwrap_or(f64::MIN)).min(s["max"].as_f64().unwrap_or(f64::MAX));
    Some(if kind == "int" { (n as i64).into() } else { ((n * 100.0).round() / 100.0).into() })
}

pub fn read(text: &str, c: &Config) -> Proposal {
    if text.trim().is_empty() {
        return Proposal { summary: "Type a goal first.".into(), ..Default::default() };
    }
    let (mut seen, mut changes, mut unknown) = (vec![], vec![], vec![]);
    for part in parts(text) {
        let found = wishes(&part);
        if found.is_empty() {
            unknown.push(format!("\"{part}\""));
        }
        for (key, value, why) in found {
            let Some(value) = fit(key, value).filter(|_| !seen.contains(&key)) else { continue };
            seen.push(key);
            if value != c.get(key) {
                changes.push(Change { key: key.into(), value, why });
            }
        }
    }
    let mut summary = format!("Understood {} setting(s) from your goal.", seen.len());
    if !unknown.is_empty() {
        summary += &format!(" Not understood: {}.", unknown.join("; "));
    }
    if seen.is_empty() {
        summary += " Try phrases like \"stop after 3 hours\", \"at least 5k dark\", \"only play at night\", \"upgrade walls\", \"don't donate\".";
    }
    Proposal { summary, changes, understood: !seen.is_empty() }
}

pub fn propose(text: &str, c: &Config) -> Vec<Change> {
    read(text, c).changes
}
