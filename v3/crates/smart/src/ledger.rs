//! The bot checks its own numbers. After a 3-star attack the loot won is what the base offered plus the league bonus, and
//! the village must have that much more. A misread counter or a new rule of the game shows up by itself, with a picture.
use crate::{add_line, commas, json_lines, session_logs, spend::NAMES, stamp, three};
use core3::{paths, say, Battle, Bot, Config, Frame};
use imgproc::{round_even, Img};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Gold per base shown.
pub const SEARCH_COST: i64 = 1700;
const TOLERANCE: [i64; 3] = [1500, 1500, 60];
/// Settings that change the village's counters besides attacks.
const SPENDING: [&str; 8] = ["UPGRADE_WALLS", "AUTO_UPGRADE_BUILDINGS", "AUTO_UPGRADE_LAB", "AUTO_UPGRADE_PETS", "AUTO_UPGRADE_EQUIPMENT",
    "COLLECT_RESOURCES", "DONATE_ENABLED", "CLAIM_EVENT_REWARDS"];

#[derive(Clone, Debug, PartialEq)]
pub struct Attack {
    pub stars: usize,
    pub offer: Option<[i64; 3]>,
    pub won: [i64; 3],
    pub flagged: bool,
}

/// All attacks known so far.
#[derive(Default)]
pub struct Book(Option<Vec<Attack>>);

/// What happened on this account since the last look at home.
#[derive(Default)]
struct Round {
    offer: Option<[i64; 3]>,
    offer_picture: Option<Img>,
    shown: i64,
    home: Option<(i64, i64)>,
    /// loot and searches of the attack that home has not confirmed yet
    pending: Option<([i64; 3], i64)>,
}

fn file() -> std::path::PathBuf {
    paths::data("logs/ledger.jsonl")
}

fn attack(v: &Value) -> Option<Attack> {
    (v["type"] == "attack").then_some(())?;
    Some(Attack {
        stars: v["stars"].as_u64()? as usize, offer: three(&v["offer"]), won: three(&v["won"])?,
        flagged: v["flags"].as_array().is_some_and(|f| !f.is_empty()),
    })
}

impl Book {
    pub fn attacks(&mut self) -> &mut Vec<Attack> {
        self.0.get_or_insert_with(|| {
            import_logs();
            json_lines(&file()).iter().filter_map(attack).collect()
        })
    }
}

/// The league bonus per win, learned from 3-star wins; 0 = not known yet.
pub fn bonus(attacks: &[Attack]) -> [i64; 3] {
    [0, 1, 2].map(|i| {
        let step = if i == 2 { 25 } else { 1000 };
        let mut seen: Vec<(i64, usize)> = vec![];
        for a in attacks.iter().filter(|a| a.stars == 3) {
            let Some(offer) = a.offer else { continue };
            let extra = a.won[i] - offer[i];
            if extra > TOLERANCE[i] {
                let extra = round_even(extra as f64 / step as f64) * step;
                match seen.iter_mut().find(|s| s.0 == extra) {
                    Some(s) => s.1 += 1,
                    None => seen.push((extra, 1)),
                }
            }
        }
        // the first of the most frequent ones
        seen.iter().rev().max_by_key(|s| s.1).filter(|s| s.1 >= 2).map_or(0, |s| s.0)
    })
}

/// (share of attacks that earn the bonus, share of the offered loot that is taken), from the last clean attacks.
pub fn win_stats(attacks: &[Attack]) -> (f64, f64) {
    let last: Vec<&Attack> = attacks.iter().rev().filter(|a| !a.flagged).take(60).collect();
    if last.len() < 5 {
        return (0.9, 0.85);
    }
    let share = |least: usize| last.iter().filter(|a| a.stars >= least).count() as f64 / last.len() as f64;
    (share(1), share(3) + (1.0 - share(3)) * 0.5)
}

/// What does not add up in one attack; empty when all is well.
pub fn check(offer: Option<[i64; 3]>, stars: usize, won: [i64; 3], bonus: [i64; 3]) -> Vec<String> {
    let Some(offer) = offer else { return vec![] };
    (0..3).filter_map(|i| {
        let (name, near, b, extra) = (NAMES[i], TOLERANCE[i], bonus[i], won[i] - offer[i]);
        let (w, o, known) = (commas(won[i]), commas(offer[i]), commas(b));
        if stars != 3 {
            return (b > 0 && extra > b + near).then(|| format!("{name}: won {w}, more than base {o} + bonus {known}"));
        }
        if extra < -near {
            Some(format!("{name}: won {w} but the base offered {o} (3 stars take it all)"))
        } else if b > 0 && extra.abs() <= near {
            Some(format!("{name}: bonus of {known} is missing"))
        } else if b > 0 && (extra - b).abs() as f64 > (near as f64).max(b as f64 * 0.02) {
            Some(format!("{name}: bonus reads {}, expected {known}", commas(extra)))
        } else {
            None
        }
    }).collect()
}

pub(crate) fn base_shown(b: &Bot, f: &Frame, offered: [i64; 3]) {
    let c = b.cfg();
    if !c.on("SMART_LEDGER") && !c.on("SMART_ECON_NEXT") {
        return;
    }
    // the numbers as the bot saw them, in case they turn out to be wrong
    let picture = c.on("SMART_LEDGER").then(|| f.crop((0, 20, 360, 260)));
    b.kept_own::<Round, _>(|r| {
        if r.offer != Some(offered) {
            r.offer = Some(offered);
            r.shown += 1;
            r.offer_picture = picture;
        }
    });
}

/// Write one attack down. The economy needs the record too; the checks speak only when they are switched on.
pub(crate) fn battle_ended(b: &Bot, f: &Frame, battle: &Battle) {
    let c = b.cfg();
    let loud = c.on("SMART_LEDGER");
    if !loud && !c.on("SMART_ECON_NEXT") {
        return;
    }
    let (seen, shown, picture) = b.kept_own::<Round, _>(|r| (r.offer, r.shown.max(1), r.offer_picture.take()));
    let offer = if battle.offered == [0; 3] { seen } else { Some(battle.offered) };
    let known = b.kept::<Book, _>(|k| bonus(k.attacks()));
    let flags = check(offer, battle.stars, battle.won, known);
    let mut entry = json!({"type": "attack", "at": stamp(b.now(), "%Y-%m-%d %H:%M:%S"), "strategy": battle.strategy, "stars": battle.stars,
        "offer": offer, "won": battle.won, "searches": shown, "th": battle.townhall, "flags": flags});
    if loud && flags.is_empty() {
        say!("[LEDGER] Numbers add up");
    } else if loud {
        let name = stamp(b.now(), "%Y%m%d-%H%M%S");
        let folder = paths::data("logs/ledger");
        let saved = f.save(&folder.join(format!("{name}_result.png"))).is_ok();
        if let Some(p) = picture {
            let _ = p.save(&folder.join(format!("{name}_offer.png")));
        }
        if saved {
            entry["screen"] = format!("{name}_result.png").into();
        }
        for flag in &flags {
            let place = if saved { format!(" (screen saved: logs/ledger/{name}_result.png)") } else { String::new() };
            say!("[LEDGER] CHECK FAILED - {flag}{place}");
        }
    }
    add_line(&file(), &entry);
    b.kept::<Book, _>(|k| k.attacks().extend(attack(&entry)));
    b.kept_own::<Round, _>(|r| r.pending = Some((battle.won, shown)));
}

fn spending(c: &Config) -> bool {
    SPENDING.iter().any(|k| c.on(k))
}

/// In the home village: did gold and elixir move by what the last attack reported?
pub(crate) fn at_home(b: &Bot, f: &Frame) {
    let after = b.vision.read_loot(f);
    let (before, pending) = b.kept_own::<Round, _>(|r| {
        let old = (r.home.replace(after), r.pending.take());
        (r.shown, r.offer) = (0, None);
        old
    });
    let (Some(before), Some((won, searches))) = (before, pending) else { return };
    if before.0 == 0 || after.0 == 0 {
        return; // not readable
    }
    let (full, spends) = (crate::spend::full(b), spending(&b.cfg()));
    let expected = [won[0] - SEARCH_COST * searches, won[1]];
    let (mut wasted, mut flags) = (Map::new(), vec![]);
    for (i, change) in [after.0 - before.0, after.1 - before.1].into_iter().enumerate() {
        let short = expected[i] - change;
        if full[i] && short > TOLERANCE[i] {
            wasted.insert(NAMES[i].into(), short.into());
            say!("[LEDGER] Lost to full storage: {} {}", commas(short), NAMES[i]);
        } else if !spends && short.abs() as f64 > (TOLERANCE[i] as f64 * 2.0).max(expected[i].abs() as f64 * 0.02) {
            let flag = format!("{}: village changed by {}, the attack reported {}", NAMES[i], commas(change), commas(expected[i]));
            say!("[LEDGER] CHECK FAILED - {flag}");
            flags.push(flag);
        }
    }
    let pair = |v: (i64, i64)| json!({"gold": v.0, "elixir": v.1});
    add_line(&file(), &json!({"type": "home", "at": stamp(b.now(), "%Y-%m-%d %H:%M:%S"), "before": pair(before), "after": pair(after),
        "expected": pair((expected[0], expected[1])), "wasted": wasted, "flags": flags}));
}

/// First use: the attacks in the session logs, so the bonus is known at once.
fn import_logs() {
    if file().exists() {
        return;
    }
    let shown = crate::economy::offer_pattern();
    let result = regex_lite::Regex::new(r"Result: (\d) star\(s\), loot (\d+)/(\d+)/(\d+) \((\w*)").expect("pattern");
    let mut rows: Vec<Value> = vec![];
    for (name, text) in session_logs() {
        let (mut offer, mut searches) = (None, 0);
        for line in text.lines() {
            if let Some(new) = crate::economy::read_offer(&shown, line) {
                if offer != Some(new) {
                    (offer, searches) = (Some(new), searches + 1);
                }
            } else if let (Some(m), Some(_)) = (result.captures(line), offer) {
                let n = |i: usize| m[i].parse::<i64>().unwrap_or(0);
                rows.push(json!({"type": "attack", "at": name, "strategy": &m[5], "stars": n(1), "offer": offer, "won": [n(2), n(3), n(4)],
                    "searches": searches.max(1), "th": null, "flags": [], "imported": true}));
                searches = 0;
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    let known = bonus(&rows.iter().filter_map(attack).collect::<Vec<_>>());
    let mut text = String::new();
    for r in &mut rows {
        if let Some(a) = attack(r) {
            r["flags"] = check(a.offer, a.stars, a.won, known).into();
        }
        text += &format!("{r}\n");
    }
    match paths::write_whole(&file(), text.as_bytes()) {
        Ok(()) => say!("[LEDGER] Imported {} attack(s) from the session logs", rows.len()),
        Err(e) => say!("[LEDGER] The attacks in the session logs could not be imported: {e}"),
    }
}

pub fn summary() -> String {
    let mut book = Book::default();
    let attacks = book.attacks();
    if attacks.is_empty() {
        return "Ledger: no attacks checked yet.".into();
    }
    let digits = regex_lite::Regex::new(r"[\d,]+").expect("pattern");
    let mut wasted = [0i64; 2];
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for v in json_lines(&file()) {
        for (sum, name) in wasted.iter_mut().zip(NAMES) {
            *sum += v["wasted"][name].as_i64().unwrap_or(0);
        }
        if v["type"] == "attack" {
            for flag in v["flags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                *kinds.entry(digits.replace_all(flag, "N").into_owned()).or_default() += 1;
            }
        }
    }
    let mut lines = vec![format!("Ledger: {} attack(s) checked, {} with numbers that do not add up.", attacks.len(),
        attacks.iter().filter(|a| a.flagged).count())];
    let b = bonus(attacks);
    if b != [0; 3] {
        lines.push(format!("League bonus per win: {} gold, {} elixir, {} dark.", commas(b[0]), commas(b[1]), commas(b[2])));
    }
    let lost: Vec<String> = wasted.iter().zip(NAMES).filter(|(v, _)| **v > 0).map(|(v, n)| format!("{} {n}", commas(*v))).collect();
    if !lost.is_empty() {
        lines.push(format!("Lost to full storages: {}.", lost.join(", ")));
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
    lines.extend(kinds.iter().take(4).map(|(k, n)| format!("  {n}x {k}")));
    lines.join("\n")
}
