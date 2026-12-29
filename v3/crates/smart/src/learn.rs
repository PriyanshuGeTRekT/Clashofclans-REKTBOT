//! Every attack is written down (logs/attacks.jsonl), and bases an army keeps failing on can be skipped.
use crate::{add_line, commas, json_lines, stamp};
use core3::{paths, say, Battle, Bot, Frame};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MOST_SKIPS: u32 = 15;

#[derive(Default)]
struct Log {
    rows: Option<Vec<Value>>,
    skips: u32,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Record {
    pub attacks: usize,
    pub stars: f64,
    pub loot: [f64; 3],
}

fn file() -> std::path::PathBuf {
    paths::data("logs/attacks.jsonl")
}

pub(crate) fn entry(now: f64, battle: &Battle) -> Value {
    let offer = |i: usize| if battle.offered == [0; 3] { Value::Null } else { battle.offered[i].into() };
    json!({"at": stamp(now, "%Y-%m-%d %H:%M:%S"), "strategy": battle.strategy, "stars": battle.stars, "gold": battle.won[0],
        "elixir": battle.won[1], "dark": battle.won[2], "offer_gold": offer(0), "offer_elixir": offer(1), "offer_dark": offer(2),
        "th": battle.townhall})
}

pub(crate) fn record(b: &Bot, entry: &Value, write: bool) {
    b.kept::<Log, _>(|l| {
        l.skips = 0;
        if write {
            add_line(&file(), entry);
            if let Some(rows) = &mut l.rows {
                rows.push(entry.clone());
            }
        }
    });
}

/// Averages per (army, Town Hall).
pub fn table(rows: &[Value]) -> BTreeMap<(String, String), Record> {
    let mut out: BTreeMap<(String, String), Record> = BTreeMap::new();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    for r in rows {
        let e = out.entry((text(&r["strategy"]), text(&r["th"]))).or_default();
        e.attacks += 1;
        e.stars += r["stars"].as_f64().unwrap_or(0.0);
        for (sum, key) in e.loot.iter_mut().zip(["gold", "elixir", "dark"]) {
            *sum += r[key].as_f64().unwrap_or(0.0);
        }
    }
    for e in out.values_mut() {
        let n = e.attacks as f64;
        e.stars /= n;
        e.loot = e.loot.map(|v| v / n);
    }
    out
}

pub fn history() -> Vec<Value> {
    json_lines(&file())
}

pub fn summary() -> String {
    let mut rows: Vec<_> = table(&history()).into_iter().collect();
    rows.sort_by_key(|(_, r)| std::cmp::Reverse(r.attacks));
    if rows.is_empty() {
        return "No attacks logged yet.".into();
    }
    let or = |s: &str, other: &str| if s.is_empty() { other.to_string() } else { s.to_string() };
    rows.iter().take(8).map(|((army, th), r)| format!("{} vs {}: {} attacks, {:.1} stars, {}k gold, {}k elixir", or(army, "?"),
        or(th, "unknown TH"), r.attacks, r.stars, commas((r.loot[0] / 1000.0).round() as i64), commas((r.loot[1] / 1000.0).round() as i64)))
        .collect::<Vec<_>>().join("\n")
}

/// Has this army a poor record against the Town Hall on the screen?
pub(crate) fn skip(b: &Bot, f: &Frame, army: &str) -> bool {
    let c = b.cfg();
    let (needed, wanted) = (c.int("SMART_LEARN_MIN_SAMPLES").max(1) as usize, c.num("SMART_LEARN_MIN_STARS"));
    let bad: Vec<(String, Record)> = b.kept::<Log, _>(|l| {
        if l.skips >= MOST_SKIPS {
            return vec![]; // never search forever
        }
        table(l.rows.get_or_insert_with(history)).into_iter()
            .filter(|((a, th), r)| a == army && !th.is_empty() && r.attacks >= needed && r.stars < wanted)
            .map(|((_, th), r)| (th, r)).collect()
    });
    if bad.is_empty() {
        return false; // the Town Hall is only looked for when it can matter
    }
    let Some((name, ..)) = b.vision.townhall(f) else { return false };
    let Some((_, r)) = bad.iter().find(|(th, _)| *th == name) else { return false };
    b.kept::<Log, _>(|l| l.skips += 1);
    say!("[SMART] Skipping {name}: {army} averages {:.1} stars there over {} attacks (wanted {wanted})", r.stars, r.attacks);
    true
}
