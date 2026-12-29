//! Community totals: how many attacks and how much loot all bots together made, sent to clashvip.io with a random id.
//! No account names, no pictures. The user decides with one switch; turning it off deletes what was not sent yet.
//! Nothing is sent before `start` is called, and nothing here can disturb an attack.
//!
//! Files, both beside the settings and never part of a release: community-stats.json holds the choice,
//! community-stats.sqlite3.json the installation's id and token and the reports that still wait.
use crate::{old_stats, web};
use core3::{paths, say};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const SERVER: &str = "https://clashvip.io/bot-stats/api.php";
const HEARTBEAT: Duration = Duration::from_secs(120);
const PAUSE: Duration = Duration::from_secs(15);
const LONGEST_PAUSE: Duration = Duration::from_secs(900);
const KEEP_SECONDS: i64 = 30 * 86400;
const MOST_WAITING: usize = 10_000;
const BATCH: usize = 50;
/// More than this from one battle is a misread number.
const MOST_LOOT: [i64; 3] = [100_000_000, 100_000_000, 1_000_000];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Running,
    Paused,
    Idle,
}

/// The id and the secret token of this installation. Deliberately without Debug: it must not get into a log.
#[derive(Clone)]
struct Identity {
    id: String,
    token: String,
}

struct Inner {
    on: bool,
    identity: Option<Identity>,
    waiting: Vec<Value>,
    thread: bool,
}

pub struct Community {
    version: String,
    state: Box<dyn Fn() -> State + Send + Sync>,
    server: String,
    inner: Mutex<Inner>,
    wake: Condvar,
}

fn choice_file() -> PathBuf {
    paths::data("community-stats.json")
}

fn data_file() -> PathBuf {
    paths::data("community-stats.sqlite3.json")
}

/// On unless it was turned off. A damaged file may have said "off", so it counts as off.
fn read_choice() -> bool {
    let read = |p: PathBuf| match std::fs::read(p) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(t) => serde_json::from_slice::<Value>(&t).is_ok_and(|v| v.is_object() && v["enabled"] != false),
    };
    // an extra bot of the farm also follows the choice made in the main one
    read(choice_file()) && read(paths::app("community-stats.json"))
}

fn identity(v: &Value) -> Option<Identity> {
    let hex = |key: &str, n: usize| v[key].as_str().filter(|s| s.len() == n && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))).map(String::from);
    Some(Identity { id: hex("installation_id", 32)?, token: hex("token", 64)? })
}

/// What an older version left behind in its database.
fn old_data() -> Option<(Option<Identity>, Vec<Value>)> {
    let [settings, queue] = old_stats::tables(&paths::data("community-stats.sqlite3"), ["settings", "queue"])?;
    let read = |c: Option<&old_stats::Cell>| serde_json::from_str::<Value>(c?.text()?).ok();
    let who = settings.iter().find(|r| r.first().and_then(|c| c.text()) == Some("identity")).and_then(|r| identity(&read(r.get(1))?));
    Some((who, queue.iter().filter_map(|r| read(r.get(2))).filter(|e| e["id"].is_string()).collect()))
}

fn load() -> Inner {
    let on = read_choice();
    if let Some(v) = std::fs::read(data_file()).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()) {
        return Inner { on, identity: identity(&v["identity"]), waiting: v["queue"].as_array().cloned().unwrap_or_default(), thread: false };
    }
    let (identity, waiting) = old_data().unwrap_or_default();
    let inner = Inner { on, identity, waiting: if on { waiting } else { vec![] }, thread: false };
    if inner.identity.is_some() {
        inner.save();
        say!("[COMMUNITY] Carried over from the older version");
    }
    inner
}

impl Inner {
    fn save(&self) {
        let who = self.identity.as_ref().map(|i| json!({"installation_id": i.id, "token": i.token}));
        crate::save_json(&data_file(), &json!({"identity": who, "queue": self.waiting}));
    }
}

fn new_id() -> String {
    // the standard library's hash keys come from the system's random numbers
    use std::hash::{BuildHasher, Hasher};
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (random(), random());
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xfff, b >> 48 & 0x3fff | 0x8000, b & 0xffff_ffff_ffff)
}

impl Community {
    /// `state` tells whether the bot runs right now.
    pub fn new(version: &str, state: impl Fn() -> State + Send + Sync + 'static) -> Arc<Community> {
        Community::with_server(version, state, SERVER)
    }

    pub fn with_server(version: &str, state: impl Fn() -> State + Send + Sync + 'static, server: &str) -> Arc<Community> {
        let version = version.trim().chars().filter(|c| c.is_ascii_alphanumeric() || ". +_-".contains(*c)).take(32).collect();
        Arc::new(Community { version, state: Box::new(state), server: server.into(), inner: Mutex::new(load()), wake: Condvar::new() })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn enabled(&self) -> bool {
        self.lock().on
    }

    /// Begin to report, when the user has not turned it off. Call it once the app is open.
    pub fn start(self: &Arc<Self>) {
        let mut i = self.lock();
        if i.on && !i.thread {
            let me = self.clone();
            i.thread = std::thread::Builder::new().name("community".into()).spawn(move || me.run()).is_ok();
        }
    }

    /// The user's choice. An error means that it could not be written and nothing changed.
    pub fn set_enabled(self: &Arc<Self>, on: bool) -> std::io::Result<()> {
        paths::write_whole(&choice_file(), json!({ "enabled": on }).to_string().as_bytes())?;
        {
            let mut i = self.lock();
            i.on = on;
            if !on && !i.waiting.is_empty() {
                i.waiting.clear();
                i.save();
            }
        }
        say!("[COMMUNITY] Aggregate reporting {}", if on { "enabled" } else { "disabled" });
        self.start();
        self.wake.notify_all();
        Ok(())
    }

    /// One finished battle. Returns at once; the thread sends it.
    pub fn record(&self, now: f64, loot: [i64; 3]) {
        let loot = loot.map(|v| v.max(0));
        let mut i = self.lock();
        if !i.on {
            return;
        }
        if loot.iter().zip(MOST_LOOT).any(|(v, most)| *v > most) {
            say!("[COMMUNITY] Skipped an out-of-range battle result");
            return;
        }
        let now = now as i64;
        i.waiting.retain(|e| e["at"].as_i64().is_some_and(|t| t >= now - KEEP_SECONDS));
        if i.waiting.len() >= MOST_WAITING {
            say!("[COMMUNITY] Local queue full; skipped new report");
            return;
        }
        i.waiting.push(json!({"id": new_id(), "at": now, "attacks": 1, "gold": loot[0], "elixir": loot[1], "dark": loot[2]}));
        i.save();
        drop(i);
        self.wake.notify_all();
    }

    pub fn waiting(&self) -> usize {
        self.lock().waiting.len()
    }

    fn ask(&self, agent: &ureq::Agent, action: &str, body: Value, who: Option<&Identity>) -> Result<Value, String> {
        let mut r = agent.post(format!("{}?action={action}", self.server)).header("Accept", "application/json")
            .header("User-Agent", "ClashRekt-CommunityStats/1").content_type("application/json");
        if let Some(w) = who {
            r = r.header("X-Installation-Id", &w.id).header("X-Installation-Token", &w.token);
        }
        match web::json(r.send(body.to_string()), 65536)? {
            (200..=299, v) if v.is_object() => Ok(v),
            (status, _) => Err(format!("HTTP {status}")),
        }
    }

    fn who(&self, agent: &ureq::Agent) -> Result<Identity, String> {
        if let Some(w) = self.lock().identity.clone() {
            return Ok(w);
        }
        let new = identity(&self.ask(agent, "register", json!({"version": self.version}), None)?).ok_or("invalid registration")?;
        let mut i = self.lock();
        i.identity = Some(new.clone());
        i.save();
        Ok(new)
    }

    /// One visit to the server: the sign of life when it is due, then the reports that wait.
    fn visit(&self, agent: &ureq::Agent, heartbeat: &mut Instant) -> Result<(), String> {
        let who = self.who(agent)?;
        if !self.enabled() {
            return Ok(());
        }
        if Instant::now() >= *heartbeat {
            let state = match (self.state)() {
                State::Running => "running",
                State::Paused => "paused",
                State::Idle => "idle",
            };
            self.ask(agent, "heartbeat", json!({"state": state, "version": self.version}), Some(&who))?;
            *heartbeat = Instant::now() + HEARTBEAT;
        }
        let batch: Vec<Value> = {
            let i = self.lock();
            i.waiting.iter().take(if i.on { BATCH } else { 0 }).cloned().collect()
        };
        if batch.is_empty() {
            return Ok(());
        }
        let answer = self.ask(agent, "events", json!({ "events": batch }), Some(&who))?;
        // only what the server names is done; the rest goes again with the same id, so nothing counts twice
        let empty = vec![];
        let list = |key: &str| if answer[key].is_null() { Some(&empty) } else { answer[key].as_array() };
        let (Some(accepted), Some(expired)) = (list("accepted"), list("expired")) else { return Err("invalid answer".into()) };
        let done: Vec<&Value> = accepted.iter().chain(expired).collect();
        if done.iter().any(|d| !batch.iter().any(|e| e["id"] == **d)) {
            return Err("invalid answer".into());
        }
        let mut i = self.lock();
        i.waiting.retain(|e| !done.iter().any(|d| e["id"] == **d));
        i.save();
        if !expired.is_empty() {
            say!("[COMMUNITY] Removed expired reports older than 30 days");
        }
        Ok(())
    }

    fn run(&self) {
        let agent = web::agent(5);
        let (mut heartbeat, mut pause, mut told) = (Instant::now(), PAUSE, None::<Instant>);
        loop {
            let failed = self.visit(&agent, &mut heartbeat).is_err();
            if failed && told.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) {
                say!("[COMMUNITY] Statistics service unavailable; reports remain queued");
                told = Some(Instant::now());
            }
            let again = Instant::now() + pause;
            pause = if failed { (pause * 2).min(LONGEST_PAUSE) } else { PAUSE };
            let mut i = self.lock();
            loop {
                if !i.on {
                    i.thread = false;
                    return;
                }
                let at = if failed || !i.waiting.is_empty() { again } else { heartbeat.max(again) };
                let left = at.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                i = self.wake.wait_timeout(i, left).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
    }
}
