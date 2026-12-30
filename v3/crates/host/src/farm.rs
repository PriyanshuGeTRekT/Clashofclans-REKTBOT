//! A farm: one extra bot for every further window of the emulator, each with its own settings, logs and dashboard in
//! `runtime/instances/<name>/`. They are listed as "name=port": `second=5565, third=5575`.
//!
//! The main bot leaves one word in the folder of an extra bot (`command`: start, stop or close), which looks there
//! every second, so it stops the way its own Stop button does and never in the middle of a tap. The file `running` says
//! which process plays there: a main bot that was closed the hard way and opened again still knows it, and there
//! are never two bots on one emulator.
use crate::{emulators::{self, Kind}, sys};
use core3::{paths, say, Config};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, TryLockError};

/// An extra bot needs up to about 8 seconds to stop and close.
const CLOSE_SECONDS: f64 = 12.0;
const FIRST_WEB_PORT: usize = 8766;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// its process
    Started(u32),
    AlreadyRunning(u32),
    /// not started, and why
    Not(String),
}

struct Bot {
    pid: u32,
    began: f64,
    port: u16,
    headless: bool,
}

/// This program is an extra bot itself.
pub fn is_extra() -> bool {
    std::env::var_os("CRB_INSTANCE_DIR").is_some()
}

/// The name of this extra bot.
pub fn own_name() -> Option<String> {
    Some(std::path::PathBuf::from(std::env::var_os("CRB_INSTANCE_DIR")?).file_name()?.to_string_lossy().into_owned())
}

/// The entries of the list, and the parts that are not name=port. Every name becomes the name of a folder.
pub fn parse(list: &str) -> (Vec<Entry>, Vec<String>) {
    let (mut out, mut bad): (Vec<Entry>, Vec<String>) = (vec![], vec![]);
    for part in list.split([',', ';', '\n']).map(str::trim).filter(|p| !p.is_empty()) {
        let entry = part.split_once('=').map(|(n, p)| (n.trim(), p.trim())).filter(|(n, p)| (1..=40).contains(&n.chars().count()) && p.len() >= 2);
        let Some((name, port)) = entry.and_then(|(n, p)| Some((n, p.parse::<u16>().ok()?))) else {
            bad.push(part.into());
            continue;
        };
        let mut clean = String::new();
        for c in name.chars() {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                clean.push(c);
            } else if !clean.ends_with('_') {
                clean.push('_');
            }
        }
        let mut base: String = clean.trim_matches('_').chars().take(24).collect();
        if base.is_empty() {
            base = format!("emulator{}", out.len() + 2);
        }
        let used = |n: &str| out.iter().any(|e| e.name.eq_ignore_ascii_case(n));
        let name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}"))).find(|n| !used(n)).unwrap_or_default();
        out.push(Entry { name, port });
    }
    (out, bad)
}

fn folder(name: &str) -> PathBuf {
    paths::app("instances").join(name)
}

/// The extra bot that is open in this folder.
fn open_bot(name: &str) -> Option<Bot> {
    let v: Value = serde_json::from_slice(&std::fs::read(folder(name).join("running")).ok()?).ok()?;
    let port = v["port"].as_str().and_then(|p| p.parse().ok()).or_else(|| v["port"].as_u64()?.try_into().ok())?;
    let bot = Bot { pid: v["pid"].as_u64()?.try_into().ok()?, began: v["created"].as_f64()?, port, headless: v["headless"] == true };
    sys::same(bot.pid, bot.began).then_some(bot)
}

/// Names of the extra bots that are open, playing or not. An extra bot is not in charge of the others.
pub fn running() -> Vec<String> {
    if is_extra() {
        return vec![];
    }
    let mut names: Vec<String> = std::fs::read_dir(paths::app("instances")).into_iter().flatten().flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| open_bot(n).is_some()).collect();
    names.sort();
    names
}

/// The adb ports the open extra bots play on.
pub fn ports() -> HashSet<u16> {
    running().iter().filter_map(|n| open_bot(n)).map(|b| b.port).collect()
}

/// Leave a word for an extra bot: start, stop or close. The last word counts.
fn tell(name: &str, word: &str) {
    if let Err(e) = paths::write_whole(&folder(name).join("command"), word.as_bytes()) {
        say!("[FARM] {name} could not be told to {word}: {e}");
    }
}

/// For the extra bot itself, every second: the word the main bot left.
pub fn take_command() -> Option<String> {
    let path = PathBuf::from(std::env::var_os("CRB_INSTANCE_DIR")?).join("command");
    let taken = path.with_file_name("command.taken");
    // taken first and read second, so no word gets lost
    std::fs::rename(&path, &taken).ok()?;
    std::fs::read_to_string(taken).ok().map(|w| w.trim().to_string()).filter(|w| !w.is_empty())
}

/// Make the folder of an extra bot and point its settings at its own window.
fn prepare(e: &Entry, main: &Config) -> std::io::Result<PathBuf> {
    let dir = folder(&e.name);
    std::fs::create_dir_all(dir.join("logs"))?;
    let path = dir.join("profiles/config.json");
    let known = std::fs::read(&path).ok().and_then(|t| serde_json::from_slice(&t).ok()).and_then(|v: Value| v.as_object().cloned());
    let mut cfg = Config(known.unwrap_or_else(|| {
        let mut m = main.clone();
        // one remote and one list of extra bots: those of the main bot
        for key in ["SMART_TELEGRAM_ENABLED", "SMART_WEB_ENABLED", "SMART_FARM_INSTANCES"] {
            m.0.shift_remove(key);
        }
        // a new bot begins with one account; its own Accounts page can switch on more
        m.set("MULTI_VILLAGE_ENABLED", false);
        m.0
    }));
    // with the name of its emulator it can open and restart its own window, but only when that can be told apart
    let kind = Kind::from_key(&main.text("EMULATOR_SELECTION")).filter(|k| emulators::has_window(*k, e.port)).unwrap_or(Kind::Other);
    cfg.set("EMULATOR_SELECTION", kind.key());
    cfg.set("EMULATOR_IP", "127.0.0.1");
    cfg.set("EMULATOR_PORT", e.port.to_string());
    paths::write_whole(&path, serde_json::to_string_pretty(&cfg.0)?.as_bytes())?;
    Ok(dir)
}

/// Ask these bots to close; one that does not listen is ended after a while. Gives those that are still there.
fn close(names: &[String], seconds: f64) -> Vec<String> {
    let mut left: Vec<(String, Bot)> = names.iter().filter_map(|n| Some((n.clone(), open_bot(n)?))).collect();
    left.iter().for_each(|(n, _)| tell(n, "close"));
    let wait = |left: &mut Vec<(String, Bot)>, seconds| sys::until(seconds, || {
        left.retain(|(n, b)| sys::same(b.pid, b.began) || {
            say!("[FARM] {n} closed");
            false
        });
        left.is_empty()
    });
    if !wait(&mut left, seconds) {
        left.iter().for_each(|(_, b)| sys::end(b.pid, true));
        // a process that was ended needs a moment to be gone
        wait(&mut left, 2.0);
    }
    left.into_iter().map(|(n, _)| n).inspect(|n| say!("[FARM] {n} is still closing")).collect()
}

#[derive(Default)]
pub struct Farm {
    /// how often Stop was pressed: a launch that is still busy gives up then
    stops: AtomicU64,
    /// one launch at a time
    busy: Mutex<()>,
}

impl Farm {
    /// Start the bots of the list SMART_FARM_INSTANCES. An entry on the port of the main bot is left out.
    pub fn launch(&self, main: &Config, headless: bool, autostart: bool) -> Vec<(Entry, Outcome)> {
        let stops = self.stops.load(SeqCst);
        let _busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<(Entry, Outcome)> = vec![];
        let mut taken: HashMap<u16, String> = main.text("EMULATOR_PORT").trim().parse().into_iter().map(|p| (p, "the main bot".into())).collect();
        let (entries, bad) = parse(&main.text("SMART_FARM_INSTANCES"));
        for part in bad {
            say!("[FARM] \"{part}\" is not name=port, left out");
        }
        for (i, e) in entries.into_iter().enumerate() {
            if self.stops.load(SeqCst) != stops {
                break; // Stop was pressed meanwhile
            }
            let old = open_bot(&e.name);
            let done = if let Some(who) = taken.get(&e.port) {
                say!("[FARM] {}: {who} already plays on port {}, left out", e.name, e.port);
                if old.is_some_and(|b| b.port == e.port) {
                    tell(&e.name, "stop");
                }
                Outcome::Not(format!("left out, {who} plays there"))
            } else {
                taken.insert(e.port, e.name.clone());
                match old {
                    Some(b) if b.port == e.port && b.headless == headless => {
                        if autostart {
                            tell(&e.name, "start");
                        }
                        Outcome::AlreadyRunning(b.pid)
                    }
                    // its port or "without a window" was changed
                    Some(_) if !close(std::slice::from_ref(&e.name), CLOSE_SECONDS).is_empty() => Outcome::Not("still closing, try again shortly".into()),
                    _ => match self.start(&e, main, headless.then_some(FIRST_WEB_PORT + i), autostart, stops) {
                        Ok(Some(pid)) => Outcome::Started(pid),
                        Ok(None) => break,
                        Err(why) => Outcome::Not(format!("could not start: {why}")),
                    },
                }
            };
            out.push((e, done));
        }
        out
    }

    /// Start one bot; None when Stop was pressed before.
    fn start(&self, e: &Entry, main: &Config, web: Option<usize>, autostart: bool, stops: u64) -> std::io::Result<Option<u32>> {
        let dir = prepare(e, main)?;
        for old in ["command", "command.taken"] {
            let _ = std::fs::remove_file(dir.join(old));
        }
        if self.stops.load(SeqCst) != stops {
            return Ok(None);
        }
        let mut c = core3::process::hidden(std::env::current_exe()?);
        c.env("CRB_INSTANCE_DIR", &dir).env("CRB_APP_DIR", paths::app("")).current_dir(paths::app(""));
        if autostart {
            c.arg("--autostart");
        }
        if let Some(port) = web {
            c.args(["--headless", "--web-port", &port.to_string()]);
        }
        let pid = sys::spawn(c)?;
        if let Some(began) = sys::started(pid) {
            let note = json!({"pid": pid, "port": e.port.to_string(), "headless": web.is_some(), "created": began});
            paths::write_whole(&dir.join("running"), note.to_string().as_bytes())?;
        }
        if self.stops.load(SeqCst) != stops {
            tell(&e.name, "stop");
        }
        say!("[FARM] {} started on port {} (pid {pid}){}", e.name, e.port, web.map_or(String::new(), |p| format!(", dashboard http://127.0.0.1:{p}/")));
        Ok(Some(pid))
    }

    /// Stop was pressed: every extra bot stops playing, its window stays open.
    pub fn stop_all(&self) -> Vec<String> {
        self.stops.fetch_add(1, SeqCst);
        let names = running();
        names.iter().for_each(|n| tell(n, "stop"));
        names
    }

    /// The main window begins to close: the extra bots stop now, `close_all` waits for them.
    pub fn close_soon(&self) {
        self.stops.fetch_add(1, SeqCst);
        running().iter().for_each(|n| tell(n, "close"));
    }

    /// Close every extra bot and wait until it is gone. Not for the thread of the window.
    pub fn close_all(&self) {
        self.close_within(CLOSE_SECONDS);
    }

    #[doc(hidden)]
    pub fn close_within(&self, seconds: f64) {
        self.stops.fetch_add(1, SeqCst);
        // a Start right after this waits here and then opens new ones
        let mut busy = None;
        sys::until(seconds, || {
            busy = match self.busy.try_lock() {
                Ok(b) => Some(b),
                Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            };
            busy.is_some()
        });
        close(&running(), seconds);
    }
}
