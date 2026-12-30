//! The optional smart features. All of them are off until switched on, and none of them can stop the bot:
//! every hook is guarded, only Stop and the other `Halt`s pass through.
pub mod canary;
pub mod cloud;
pub mod community;
pub mod economy;
pub mod events;
pub mod goals;
pub mod heal;
pub mod learn;
pub mod ledger;
pub mod lost;
mod old_stats;
pub mod remote;
pub mod schedule;
pub mod spend;
pub mod townhall;
mod web;

use core3::{say, Battle, Bot, Brain, Frame, Gate, Pt, Res};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::Arc;

/// The point that makes the attack start at the side with the shortest way to the Town Hall.
pub type Entry = Box<dyn Fn(&Bot, &Frame, Pt) -> Option<Pt> + Send + Sync>;

/// What the smart features ask other parts of the bot.
pub struct Links {
    /// is there a wall left to upgrade on this account?
    pub walls_left: Box<dyn Fn(&Bot) -> bool + Send + Sync>,
    /// is it time to craft in the Forge?
    pub craft_due: Box<dyn Fn(&Bot) -> bool + Send + Sync>,
    /// when the next Builder Base visit may start
    pub builder_visit: Box<dyn Fn(&Bot) -> f64 + Send + Sync>,
    /// the accounts being played in turn
    pub accounts: Box<dyn Fn(&Bot) -> Vec<String> + Send + Sync>,
}

impl Default for Links {
    fn default() -> Links {
        Links {
            walls_left: Box::new(|_| false),
            craft_due: Box::new(|_| false),
            builder_visit: Box::new(|_| f64::MAX),
            accounts: Box::new(|_| economy::enabled_accounts()),
        }
    }
}

pub struct Smart {
    entry: Entry,
    links: Links,
    remote: Option<Arc<remote::Remote>>,
    community: Option<Arc<community::Community>>,
}

impl Smart {
    pub fn new(entry: Entry) -> Smart {
        Smart { entry, links: Links::default(), remote: None, community: None }
    }

    pub fn links(mut self, links: Links) -> Smart {
        self.links = links;
        self
    }

    /// Messages about battles go to the phone.
    pub fn remote(mut self, remote: Arc<remote::Remote>) -> Smart {
        self.remote = Some(remote);
        self
    }

    /// Finished farm battles count in the community totals, when sharing is on.
    pub fn community(mut self, community: Arc<community::Community>) -> Smart {
        self.community = Some(community);
        self
    }

    fn tell(&self, b: &Bot, text: &str) {
        if let Some(r) = &self.remote {
            r.tell(&b.cfg(), text);
        }
    }

    fn after_battle(&self, b: &Bot, f: &Frame, battle: &Battle) {
        let c = b.cfg();
        let farm = battle.kind.is_empty() || battle.kind == "farm";
        if farm {
            ledger::battle_ended(b, f, battle);
            economy::battle_ended(b);
        }
        let entry = learn::entry(b.now(), battle);
        if farm {
            learn::record(b, &entry, c.on("SMART_LEARN_LOG") || c.on("SMART_LEARN_SKIP"));
        }
        if c.on("SMART_REPLAY") {
            events::record(b, "attack", entry, Some(f));
        }
        let kind = if farm { String::new() } else { format!("{} ", battle.kind) };
        let [gold, elixir, dark] = battle.won.map(commas);
        let army = if battle.strategy.is_empty() { "?" } else { &battle.strategy };
        self.tell(b, &format!("{} {} star(s), {gold} gold, {elixir} elixir, {dark} dark ({army}).",
            capital(&format!("{kind}attack done:")), battle.stars));
    }
}

/// Run one smart feature: when it breaks, say so (at most once a minute) and go on with `otherwise`.
fn guard<T>(b: &Bot, what: &str, otherwise: T, run: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|e| {
        let timer = format!("smart failed: {what}");
        if b.due(&timer) {
            b.later(&timer, 60.0);
            let why = e.downcast_ref::<String>().map(String::as_str).or_else(|| e.downcast_ref::<&str>().copied()).unwrap_or("unknown");
            say!("[SMART] {what} failed: {why}");
        }
        otherwise
    })
}

impl Brain for Smart {
    fn skip_base(&self, b: &Bot, f: &Frame, offered: [i64; 3], strategy: &str) -> bool {
        guard(b, "search", false, || {
            let c = b.cfg();
            ledger::base_shown(b, f, offered);
            // always shown the base, so it keeps learning
            let poor = c.on("SMART_ECON_NEXT") && economy::skip(b, offered);
            (c.on("SMART_SPEND_AWARE") && spend::skip(b, offered)) || (c.on("SMART_LEARN_SKIP") && learn::skip(b, f, strategy)) || poor
        })
    }

    fn entry_point(&self, b: &Bot, f: &Frame, townhall: Pt) -> Pt {
        guard(b, "base reader", townhall, || {
            let on = b.cfg().text("SMART_BASE_READER") == "redline";
            on.then(|| (self.entry)(b, f, townhall)).flatten().unwrap_or(townhall)
        })
    }

    fn battle_ended(&self, b: &Bot, f: &Frame, battle: &Battle) {
        if let Some(c) = self.community.as_ref().filter(|_| battle.kind.is_empty() || battle.kind == "farm") {
            guard(b, "community statistics", (), || c.record(b.now(), battle.won));
        }
        guard(b, "battle end", (), || self.after_battle(b, f, battle));
    }

    fn at_home(&self, b: &Bot, f: &Frame) -> Res<Option<Gate>> {
        guard(b, "home", Ok(None), || {
            let c = b.cfg();
            if ["SMART_SPEND_AWARE", "SMART_ECON_NEXT", "SMART_LEDGER"].iter().any(|k| c.on(k)) {
                spend::read_home(b, f);
            }
            if c.on("SMART_LEDGER") {
                ledger::at_home(b, f);
            }
            if c.on("SMART_CANARY") {
                canary::check_version(b)?;
            }
            Ok(None)
        })
    }

    fn storages_full(&self, b: &Bot, f: &Frame) -> Res<Option<Gate>> {
        let c = b.cfg();
        if !c.on("SMART_SPEND_AWARE") && !c.on("SMART_ECON_IDLE_WHEN_FULL") {
            return Ok(None);
        }
        guard(b, "home", Ok(None), || {
            spend::read_home(b, f);
            economy::when_full(b, f, &self.links)
        })
    }

    fn heal(&self, b: &Bot, f: &Frame, key: &str) -> bool {
        b.cfg().on("SMART_SELF_HEAL") && guard(b, "self-heal", false, || heal::heal(b, f, key))
    }

    fn rescue(&self, b: &Bot) -> Res<bool> {
        guard(b, "lost", Ok(false), || {
            if b.cfg().on("SMART_REPLAY") {
                let f = b.grab_plain()?;
                events::record(b, "recovery", json!({"note": "The bot lost its way and started recovery"}), Some(&f));
            }
            if b.cfg().on("SMART_RESCUE") { lost::rescue(b) } else { Ok(false) }
        })
    }

    fn event(&self, b: &Bot, kind: &str, text: &str, data: Value, f: Option<&Frame>) {
        guard(b, "event", (), || {
            if b.cfg().on("SMART_REPLAY") {
                let mut all = json!({ "note": text });
                if let (Some(all), Some(more)) = (all.as_object_mut(), data.as_object()) {
                    all.extend(more.clone());
                }
                events::record(b, kind, all, f);
            }
            if kind.contains("battle") || kind.contains("attack") {
                self.tell(b, text);
            }
        })
    }
}

/// What the attack log and the ledger know, for the phone and the window.
pub fn summary() -> String {
    format!("{}\n\n{}", learn::summary(), ledger::summary())
}

// ---- small helpers ----

fn local(t: f64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt((t * 1000.0) as i64).single().unwrap_or_else(chrono::Local::now)
}

fn stamp(t: f64, format: &str) -> String {
    local(t).format(format).to_string()
}

/// 1234567 as 1,234,567
pub fn commas(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The objects of a file with one JSON object per line; damaged lines are left out.
fn json_lines(path: &Path) -> Vec<Value> {
    let text = std::fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&text).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn add_line(path: &Path, v: &Value) {
    use std::io::Write;
    let write = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
        f.write_all(format!("{v}\n").as_bytes())
    };
    if let Err(e) = write() {
        say!("[SMART] {} could not be written: {e}", path.file_name().unwrap_or_default().to_string_lossy());
    }
}

fn save_json(path: &Path, v: &Value) {
    if let Err(e) = core3::paths::write_whole(path, v.to_string().as_bytes()) {
        say!("[SMART] {} could not be written: {e}", path.file_name().unwrap_or_default().to_string_lossy());
    }
}

/// Gold, elixir and dark elixir out of a JSON list.
fn three(v: &Value) -> Option<[i64; 3]> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(|v| v.as_i64().or(v.as_f64().map(|f| f as i64)));
    Some([n(0)?, n(1)?, n(2)?])
}

/// The session logs that are still there, oldest first: (time in the name, text).
fn session_logs() -> Vec<(String, String)> {
    let mut files: Vec<_> = std::fs::read_dir(core3::paths::data("logs")).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("log-")) && p.extension().is_some_and(|x| x == "txt")).collect();
    files.sort();
    files.iter().filter_map(|p| {
        let name = p.file_stem()?.to_string_lossy().trim_start_matches("log-").to_string();
        Some((name, String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned()))
    }).collect()
}
