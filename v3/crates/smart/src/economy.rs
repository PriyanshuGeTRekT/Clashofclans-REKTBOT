//! Pick bases by loot per hour. Pressing Next costs seconds and a little gold, an attack costs minutes, so for every
//! cut-off "attack only bases worth at least X" the loot per hour is
//!     (average loot of the bases above X + bonus - gold for the Nexts) / (attack time + time for the Nexts)
//! and the bot uses the X with the best result. It measures all of that itself: the bases it is shown, how long an attack
//! and a Next take, and the league bonus. A full resource counts as nothing.
//! Also here: what to do when every storage is full.
use crate::ledger::{self, Book, SEARCH_COST};
use crate::{commas, save_json, schedule, session_logs, spend, three, Links};
use core3::{config, paths, say, Bot, Config, Frame, Gate, Res};
use regex_lite::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// Bases seen before the rule is trusted, and remembered at most (old ones drop out as the league changes).
pub const LEAST_BASES: usize = 20;
const MOST_BASES: usize = 400;
/// A cut-off needs this many remembered bases above it, and at least the square root of all: with few bases the richest
/// ones are luck, and the bot would search for a base that hardly ever comes.
const LEAST_ABOVE: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Said {
    Nothing,
    Learning,
    AllFull,
}

struct Economy {
    offers: Vec<[i64; 3]>,
    /// seconds from one accepted base to the next base shown, and from one skipped base to the next
    attack: f64,
    next: f64,
    last: Option<([i64; 3], f64, bool)>,
    candidate: Option<f64>,
    accepted: Option<f64>,
    skips: i64,
    said: Said,
}

#[derive(Debug, PartialEq)]
pub struct Rule {
    pub cutoff: f64,
    pub per_hour: f64,
    pub per_hour_all: f64,
    pub skips: f64,
}

fn file() -> std::path::PathBuf {
    paths::data("logs/economy.json")
}

pub(crate) fn offer_pattern() -> Regex {
    Regex::new(r"\[SEARCH\] ?G:(\d+) E:(\d+) D:(\d+)").expect("pattern")
}

pub(crate) fn read_offer(p: &Regex, line: &str) -> Option<[i64; 3]> {
    let m = p.captures(line)?;
    Some([m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?])
}

impl Default for Economy {
    fn default() -> Economy {
        let saved: Option<Value> = std::fs::read(file()).ok().and_then(|t| serde_json::from_slice(&t).ok());
        let time = |key: &str, usual: f64| saved.as_ref().and_then(|v| v[key].as_f64()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(usual);
        let mut offers = match saved.as_ref().and_then(|v| v["offers"].as_array()) {
            Some(list) => list.iter().filter_map(three).collect(),
            None => offers_in_logs(),
        };
        offers.drain(..offers.len().saturating_sub(MOST_BASES));
        Economy { offers, attack: time("cycle", 200.0), next: time("next", 6.0), last: None, candidate: None, accepted: None, skips: 0, said: Said::Nothing }
    }
}

/// First use: the bases already written in the session logs.
fn offers_in_logs() -> Vec<[i64; 3]> {
    let pattern = offer_pattern();
    let mut out = vec![];
    for (_, text) in session_logs() {
        let mut seen: Vec<[i64; 3]> = text.lines().filter_map(|l| read_offer(&pattern, l)).collect();
        seen.dedup();
        out.extend(seen.into_iter().filter(|o| *o != [0; 3]));
    }
    out
}

/// A base in gold; a full resource is worth nothing.
pub fn worth(offer: [i64; 3], full: [bool; 3], dark_weight: f64) -> f64 {
    let part = |i: usize, weight: f64| if full[i] { 0.0 } else { offer[i] as f64 * weight };
    part(0, 1.0) + part(1, 1.0) + part(2, dark_weight)
}

pub struct Costs {
    /// the bonus times the chance to get it
    pub bonus: f64,
    /// share of a base's loot that is taken
    pub taken: f64,
    pub attack_seconds: f64,
    pub next_seconds: f64,
    pub next_gold: f64,
}

pub fn best_rule(mut values: Vec<f64>, c: &Costs, most_skips: f64) -> Option<Rule> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    // loot per second when only values[start..] are attacked, and the Nexts that takes per attack
    let rate = |sum: f64, start: usize| {
        let above = (n - start) as f64;
        let skips = n as f64 / above - 1.0;
        ((c.taken * sum / above + c.bonus - c.next_gold * skips) / (c.attack_seconds + c.next_seconds * skips), skips)
    };
    let mut sum: f64 = values.iter().sum();
    let all = rate(sum, 0).0;
    let mut best = (*values.first()?, all, 0.0);
    for start in 1..n {
        sum -= values[start - 1];
        let above = n - start;
        if values[start] == values[start - 1] {
            continue;
        }
        if above < LEAST_ABOVE || (above as f64) < (n as f64).sqrt() || n as f64 / above as f64 - 1.0 > most_skips {
            break;
        }
        let (r, skips) = rate(sum, start);
        if r > best.1 {
            best = (values[start], r, skips);
        }
    }
    Some(Rule { cutoff: best.0, per_hour: best.1 * 3600.0, per_hour_all: all * 3600.0, skips: best.2 })
}

fn or(v: i64, usual: i64) -> i64 {
    if v == 0 { usual } else { v }
}

fn most_skips(c: &Config) -> i64 {
    or(c.int("SMART_ECON_MAX_SKIPS"), 15)
}

fn dark_weight(c: &Config) -> f64 {
    or(c.int("SMART_ECON_DARK_WEIGHT"), 60) as f64
}

impl Economy {
    /// None while there is still too little to go by.
    fn rule(&self, c: &Config, full: [bool; 3], bonus: [i64; 3], (wins, taken): (f64, f64)) -> Option<Rule> {
        if self.offers.len() < LEAST_BASES {
            return None;
        }
        let weight = dark_weight(c);
        let costs = Costs {
            bonus: wins * worth(bonus, full, weight), taken, attack_seconds: self.attack, next_seconds: self.next,
            next_gold: if full[0] { 0.0 } else { SEARCH_COST as f64 },
        };
        best_rule(self.offers.iter().map(|o| worth(*o, full, weight)).collect(), &costs, most_skips(c) as f64)
    }

    fn measure(&mut self, now: f64, offer: [i64; 3]) {
        if let Some((_, at, true)) = self.last {
            if (1.0..=40.0).contains(&(now - at)) {
                self.next += 0.2 * (now - at - self.next);
            }
        }
        if let Some(at) = self.accepted.take() {
            if (45.0..=900.0).contains(&(now - at)) {
                self.attack += 0.2 * (now - at - self.attack);
            }
        }
        if offer != [0; 3] {
            self.offers.push(offer);
            self.offers.drain(..self.offers.len().saturating_sub(MOST_BASES));
        }
        let tenth = |v: f64| (v * 10.0).round() / 10.0;
        save_json(&file(), &json!({"offers": self.offers, "cycle": tenth(self.attack), "next": tenth(self.next)}));
    }

    fn judge(&mut self, c: &Config, offer: [i64; 3], full: [bool; 3], rule: Option<Rule>) -> bool {
        let Some(rule) = rule else {
            if std::mem::replace(&mut self.said, Said::Learning) != Said::Learning {
                say!("[ECONOMY] Learning what bases offer here ({}/{LEAST_BASES} seen), no skipping yet", self.offers.len());
            }
            return false;
        };
        if full == [true; 3] {
            if std::mem::replace(&mut self.said, Said::AllFull) != Said::AllFull {
                say!("[ECONOMY] Every storage is full: no base is worth anything right now. Spend something, or switch on \
                      \"Rest when every storage is full\"");
            }
            return false;
        }
        self.said = Said::Nothing;
        let value = worth(offer, full, dark_weight(c));
        let k = |v: f64| commas((v / 1000.0).round() as i64);
        let text = format!("[ECONOMY] Base worth {}k, break-even {}k", k(value), k(rule.cutoff));
        let most = most_skips(c);
        if value < rule.cutoff && self.skips < most {
            self.skips += 1;
            say!("{text} -> Next ({}/{most})", self.skips);
            return true;
        }
        self.skips = 0;
        if value < rule.cutoff {
            say!("{text}, but {most} bases were skipped in a row -> attack");
        } else {
            say!("{text} -> attack (about {:.0}M an hour this way, {:.0}M attacking everything)", rule.per_hour / 1e6, rule.per_hour_all / 1e6);
        }
        false
    }
}

/// Does searching on pay more per hour than attacking this base?
pub(crate) fn skip(b: &Bot, offer: [i64; 3]) -> bool {
    let (c, now, full) = (b.cfg(), b.now(), spend::full(b));
    let (bonus, wins) = b.kept::<Book, _>(|k| (ledger::bonus(k.attacks()), ledger::win_stats(k.attacks())));
    b.kept::<Economy, _>(|e| {
        if let Some((_, _, answer)) = e.last.filter(|l| l.0 == offer) {
            return answer; // the same base read again
        }
        e.measure(now, offer);
        let rule = e.rule(&c, full, bonus, wins);
        let skip = e.judge(&c, offer, full, rule);
        if !skip {
            e.candidate = Some(now);
        }
        e.last = Some((offer, now, skip));
        skip
    })
}

/// An attack really happened: its time counts from the moment the base was accepted.
pub(crate) fn battle_ended(b: &Bot) {
    if b.cfg().on("SMART_ECON_NEXT") {
        b.kept::<Economy, _>(|e| (e.accepted, e.last, e.skips) = (e.candidate, None, 0));
    }
}

/// The rule in words, for the window. `full` as last seen at home (`spend::full`), or all false.
pub fn report(c: &Config, full: [bool; 3]) -> String {
    let (e, mut book) = (Economy::default(), Book::default());
    let attacks = book.attacks();
    match e.rule(c, full, ledger::bonus(attacks), ledger::win_stats(attacks)) {
        None => format!("Economy: still learning ({}/{LEAST_BASES} bases seen).", e.offers.len()),
        Some(r) => format!("Economy: {} bases remembered. Break-even is a base worth {} (about {:.1} Next per attack). Expected {:.0}M an hour, \
            against {:.0}M attacking everything. Measured: {:.0} s per attack, {:.1} s per Next.", e.offers.len(), commas(r.cutoff.round() as i64),
            r.skips, r.per_hour / 1e6, r.per_hour_all / 1e6, e.attack, e.next),
    }
}

// ---- every storage is full ----

/// An account seen full longer ago may have room again (raided, upgraded).
const MARK_SECONDS: f64 = 3600.0;

#[derive(Default)]
struct Full {
    /// accounts whose Builder Base was visited since they were full, and those where the boat was not found
    visited: HashSet<String>,
    no_boat: HashSet<String>,
    seen: HashMap<String, f64>,
}

/// The accounts switched on in the account list.
pub fn enabled_accounts() -> Vec<String> {
    let list: Value = std::fs::read(paths::data("profiles/active_profiles.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    match list["profiles"].as_object() {
        Some(p) => p.iter().filter(|(n, on)| on.as_bool() == Some(true) && paths::data("profiles").join(n).is_dir()).map(|(n, _)| n.clone()).collect(),
        None => config::accounts(),
    }
}

fn me(b: &Bot) -> String {
    b.account().unwrap_or_default()
}

/// The Builder Base visit could not start: rest or switch instead for as long as this account stays full.
pub fn builder_base_unavailable(b: &Bot) {
    let me = me(b);
    b.kept::<Full, _>(|m| m.no_boat.insert(me));
}

/// Remember whether this account's storages are all full. True when that is so for every account in the list: then it is
/// time to rest, and afterwards all of them are looked at again.
pub fn mark_full(b: &Bot, accounts: &[String], full: bool) -> bool {
    let (me, now, forever) = (me(b), b.now(), b.cfg().on("SWITCH_ON_LOOT_FULL"));
    b.kept::<Full, _>(|m| {
        if !full {
            m.seen.remove(&me);
            return false;
        }
        m.seen.insert(me, now);
        let all = accounts.iter().all(|a| m.seen.get(a).is_some_and(|t| forever || now - t < MARK_SECONDS));
        if all {
            m.seen.clear();
        }
        all
    })
}

/// Home and Builder Base in turn: that part of the bot decides by itself what happens when home is full.
fn takes_turns(c: &Config) -> bool {
    c.on("BB_ROTATE") && c.on("BB_ATTACKS_ENABLED") && !c.on("BB_ONLY") && !c.on("DONATE_ONLY") && !(c.on("CLAN_GAMES") && c.on("CG_ONLY"))
}

/// With every storage full, go where loot still counts: the Builder Base, then the next account. Rest only when there is
/// nowhere to go.
pub(crate) fn when_full(b: &Bot, f: &Frame, links: &Links) -> Res<Option<Gate>> {
    let (c, me) = (b.cfg(), me(b));
    if takes_turns(&c) {
        return Ok(None);
    }
    if spend::full(b) != [true; 3] {
        b.kept::<Full, _>(|m| {
            m.visited.remove(&me);
            m.no_boat.remove(&me);
            m.seen.remove(&me);
        });
        return Ok(None);
    }
    // walls or the Forge will take the overflow in a moment
    if (c.on("UPGRADE_WALLS") && (links.walls_left)(b) && b.vision.builders_free(f).unwrap_or(0) > 0) || (links.craft_due)(b) {
        return Ok(None);
    }
    let accounts = if c.on("MULTI_VILLAGE_ENABLED") { (links.accounts)(b) } else { vec![] };
    let several = accounts.len() > 1;
    let builder_base = c.on("BB_ATTACKS_ENABLED") && !b.kept::<Full, _>(|m| m.no_boat.contains(&me));
    let next_visit = if builder_base && !several { (links.builder_visit)(b) } else { f64::MAX };
    // one visit at once; with a single account the later ones keep to their usual time, so the chores at home still run
    if builder_base && (b.kept::<Full, _>(|m| m.visited.insert(me.clone())) || next_visit <= b.now()) {
        say!("[SMART] Every storage is full: playing Builder Base battles instead of resting");
        return Ok(Some(Gate::BuilderBase));
    }
    if several {
        b.kept::<Full, _>(|m| m.visited.remove(&me));
        if !mark_full(b, &accounts, true) {
            say!("[SMART] Every storage is full: switching to the next account");
            return Ok(Some(Gate::SwitchAccount));
        }
        say!("[SMART] Every storage of every account is full");
    }
    let mut minutes = or(c.int("SMART_ECON_IDLE_MINUTES"), 30).max(1) as f64;
    if next_visit < f64::MAX {
        minutes = minutes.min(((next_visit - b.now()) / 60.0).floor() + 1.0).max(1.0);
    }
    schedule::idle(b, minutes * 60.0, "Every storage is full, nothing more can be kept")?;
    Ok(Some(Gate::Relaunch))
}
