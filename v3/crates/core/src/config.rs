//! The settings: the same files and rules as version 2 (profiles/config.json and profiles/<account>/config.json).
use crate::{paths, say};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::SystemTime;

/// Settings an account has for itself, listed in its file.
pub const OWN: &str = "_own";

/// Everything known about the settings: names, kinds, limits, texts, pages.
pub fn catalogue() -> &'static Value {
    static C: OnceLock<Value> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("../data/settings.json")).expect("settings.json"))
}

pub fn setting(key: &str) -> Option<&'static Value> {
    catalogue()["settings"].as_array()?.iter().find(|s| s["key"] == key)
}

fn listed(list: &str, key: &str) -> bool {
    catalogue()[list].as_array().is_some_and(|l| l.iter().any(|k| k == key))
}

pub fn is_global(key: &str) -> bool {
    // the web page, the messages and the extra bots belong to the program, not to a village
    listed("global_keys", key) || ["SMART_WEB_", "SMART_TELEGRAM_", "SMART_DISCORD_", "SMART_FARM_"].iter().any(|p| key.starts_with(p))
}

pub fn default_of(key: &str) -> Value {
    let d = &catalogue()["defaults"][key];
    if !d.is_null() { d.clone() } else { setting(key).map(|s| s["default"].clone()).unwrap_or(Value::Null) }
}

/// "Army to use" set to the army that is trained now.
pub const CURRENT_ARMY: i64 = 8;

/// What "Only attacks" and "Only Clan Games" leave out.
const ONLY_SKIPS: &[&str] = &[
    "COLLECT_RESOURCES", "CLAIM_EVENT_REWARDS", "REMOVE_OBSTACLES", "TREASURY_COLLECT", "RAID_MEDALS_BUY", "HELPER_HUT_ENABLED",
    "SUPER_TROOP_ENABLED", "AUTO_UPGRADE_BUILDINGS", "AUTO_UPGRADE_LAB", "AUTO_UPGRADE_PETS", "AUTO_UPGRADE_EQUIPMENT", "UPGRADE_WALLS",
    "BB_ATTACKS_ENABLED", "BB_ONLY", "DONATE_ENABLED", "DONATE_ONLY", "WAR_ATTACKS_ENABLED", "RANKED_ATTACKS_ENABLED",
    "CAPITAL_RAIDS_ENABLED", "CAPITAL_CONTRIBUTE", "FORGE_COLLECT", "FORGE_CRAFT", "SMART_ECON_IDLE_WHEN_FULL", "SMART_SPEND_AWARE",
    "SWITCH_ON_LOOT_FULL", "SWITCH_ON_BUILDERS_BUSY",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config(pub Map<String, Value>);

impl Config {
    pub fn get(&self, key: &str) -> Value {
        self.0.get(key).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| default_of(key))
    }

    /// These settings as the bot uses them: an "only" mode switches off what it leaves out.
    pub fn effective(mut self) -> Config {
        let off = |c: &mut Config, keys: &[&str]| keys.iter().for_each(|k| c.set(k, false));
        if self.on("HOME_ATTACK_ONLY") {
            off(&mut self, ONLY_SKIPS);
            off(&mut self, &["CLAN_GAMES", "CG_ONLY", "BB_ROTATE", "REQUEST_DONATIONS"]);
        } else if self.on("CLAN_GAMES") && self.on("CG_ONLY") {
            off(&mut self, ONLY_SKIPS);
        }
        // Loot Maxxing has an army setting of its own, the one the window shows: "the trained army" counts there too
        if self.on("LOOTMAX_ENABLED") {
            self.set("SELECTED_ARMY_SLOT", self.int("LOOTMAX_ARMY_SLOT"));
        }
        self
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn set(&mut self, key: &str, v: impl Into<Value>) {
        self.0.insert(key.into(), v.into());
    }

    /// True for true, a number other than 0 and a text that is not empty.
    pub fn on(&self, key: &str) -> bool {
        match self.get(key) {
            Value::Bool(b) => b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            Value::Null => false,
        }
    }

    pub fn num(&self, key: &str) -> f64 {
        let read = |v: &Value| match v {
            Value::Bool(b) => Some(*b as i32 as f64),
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok().filter(|v: &f64| v.is_finite()),
            _ => None,
        };
        read(&self.get(key)).or_else(|| read(&default_of(key))).unwrap_or(0.0)
    }

    pub fn int(&self, key: &str) -> i64 {
        self.num(key) as i64
    }

    pub fn text(&self, key: &str) -> String {
        match self.get(key) {
            Value::String(s) => s,
            Value::Bool(false) | Value::Null => String::new(),
            v => v.to_string(),
        }
    }

    /// A text with commas (or a list) as single names.
    pub fn names(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Value::Array(a) => a.iter().filter_map(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            _ => self.text(key).split([',', ';', '\n']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        }
    }
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

fn path_of(account: Option<&str>) -> PathBuf {
    match account {
        Some(a) => paths::data("profiles").join(a).join("config.json"),
        None => paths::data("profiles/config.json"),
    }
}

type Kept = HashMap<PathBuf, (Option<SystemTime>, u64, Map<String, Value>)>;

/// The files as they were read last: the window asks for them after every change of anything.
fn kept() -> std::sync::MutexGuard<'static, Kept> {
    static K: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);
    K.lock().unwrap_or_else(|e| e.into_inner())
}

/// None when there is no file, or a damaged one. An error when it is there but another program does not let it be read:
/// nobody may write a new one over it then.
fn read(path: &Path) -> std::io::Result<Option<Map<String, Value>>> {
    let stamp = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len()));
    let mut attempt = 0;
    loop {
        let now = stamp(path);
        if let (Some((time, size)), Some(k)) = (now, kept().get(path)) {
            if time.is_some() && (k.0, k.1) == (time, size) {
                return Ok(Some(k.2.clone()));
            }
        }
        match std::fs::read(path) {
            Ok(b) => {
                let text = String::from_utf8_lossy(&b);
                let Ok(Value::Object(m)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) else {
                    // keep the damaged file: it may hold somebody's settings
                    let _ = std::fs::copy(path, path.with_extension("json.damaged"));
                    return Ok(None);
                };
                if let Some((time, size)) = now {
                    kept().insert(path.into(), (time, size, m.clone()));
                }
                return Ok(Some(m));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) if attempt == 9 => return Err(e),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(30)),
        }
        attempt += 1;
    }
}

fn write(cfg: &Map<String, Value>, account: Option<&str>) -> std::io::Result<()> {
    let mut m = cfg.clone();
    match account {
        Some(_) => m.retain(|k, _| !is_global(k)),
        None => {
            m.shift_remove(OWN);
        }
    }
    let path = path_of(account);
    kept().remove(&path);
    paths::write_whole(&path, serde_json::to_string_pretty(&m)?.as_bytes())
}

fn fill(m: &mut Map<String, Value>, main: Option<&Map<String, Value>>) -> bool {
    let before = m.len();
    let Some(all) = catalogue()["defaults"].as_object() else { return false };
    for (k, v) in all {
        if !m.contains_key(k) && !(main.is_some() && is_global(k)) {
            m.insert(k.clone(), main.and_then(|c| c.get(k)).unwrap_or(v).clone());
        }
    }
    m.len() != before
}

fn load_main() -> std::io::Result<Map<String, Value>> {
    let mut m = read(&path_of(None))?.unwrap_or_default();
    if fill(&mut m, None) {
        let _ = write(&m, None);
    }
    Ok(m)
}

/// The settings that were read last, for a moment in which the file can't be read.
fn last(path: &Path, why: std::io::Error) -> Map<String, Value> {
    say!("[CONFIG] {} can't be read right now ({why}), going on with what it said before", path.display());
    kept().get(path).map(|k| k.2.clone()).unwrap_or_default()
}

/// The main settings, or those of an account on top of them.
pub fn load(account: Option<&str>) -> Config {
    let _l = lock();
    let mut main = load_main().unwrap_or_else(|e| {
        let mut m = last(&path_of(None), e);
        fill(&mut m, None);
        m
    });
    if let Some(a) = account {
        let start = || {
            let mut m = main.clone();
            m.retain(|k, _| !is_global(k));
            m
        };
        let found = read(&path_of(account));
        let there = found.is_ok(); // a file that can't be read now is not written again
        let found = found.unwrap_or_else(|e| Some(last(&path_of(account), e)));
        let new = found.is_none();
        let mut own = found.unwrap_or_else(start);
        let extra = own.keys().any(|k| is_global(k));
        own.retain(|k, _| !is_global(k));
        if (fill(&mut own, Some(&main)) || new || extra) && there {
            let _ = write(&own, Some(a));
        }
        main.extend(own.into_iter().filter(|(_, v)| !v.is_null()));
    }
    Config(main)
}

pub fn save(cfg: &Config, account: Option<&str>) -> std::io::Result<()> {
    let _l = lock();
    write(&cfg.0, account)
}

/// Names of the accounts that have settings.
pub fn accounts() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(paths::data("profiles")) else { return vec![] };
    let mut names: Vec<String> = dir.flatten().filter(|e| e.path().join("config.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn own_list(m: &Map<String, Value>) -> Vec<String> {
    m.get(OWN).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Change one setting. A main setting also changes for every account without a value of its own.
pub fn change(key: &str, value: Value, account: Option<&str>) -> std::io::Result<()> {
    let _l = lock();
    let mut main = load_main()?;
    if let Some(a) = account.filter(|_| !is_global(key)) {
        let mut m = read(&path_of(Some(a)))?.unwrap_or_else(|| main.clone());
        let mut own = own_list(&m);
        own.retain(|k| k != key);
        if main.get(key) != Some(&value) {
            own.push(key.into());
        }
        own.sort();
        m.insert(OWN.into(), own.into());
        m.insert(key.into(), value);
        return write(&m, Some(a));
    }
    let old = main.insert(key.into(), value.clone());
    write(&main, None)?;
    if is_global(key) || old.as_ref() == Some(&value) {
        return Ok(());
    }
    for a in accounts() {
        let Some(mut m) = read(&path_of(Some(&a)))? else { continue };
        let mut own = own_list(&m);
        if own.iter().any(|k| k == key) {
            continue;
        }
        match m.get(key) {
            // it differed before accounts had this list
            Some(v) if Some(v) != old.as_ref() => {
                if *v == default_of(key) {
                    continue; // filled in by an update: follows from the next change on
                }
                own.push(key.into());
                own.sort();
                m.insert(OWN.into(), own.into());
            }
            _ => {
                m.insert(key.into(), value.clone());
            }
        }
        write(&m, Some(&a))?;
    }
    Ok(())
}

/// (setting, main value, value of the account) wherever the two differ.
pub fn own_settings(account: &str) -> Vec<(String, Value, Value)> {
    let main = load(None);
    let _l = lock();
    read(&path_of(Some(account))).ok().flatten().unwrap_or_default().into_iter()
        .filter(|(k, v)| !is_global(k) && !listed("learned_keys", k) && k != OWN && !v.is_null() && main.get(k) != *v)
        .map(|(k, v)| (k.clone(), main.get(&k), v)).collect()
}

/// Give an account the main settings again; what the bot learned about it stays.
pub fn reset_account(account: &str) -> std::io::Result<()> {
    let _l = lock();
    let old = read(&path_of(Some(account)))?.unwrap_or_default();
    let mut m = load_main()?;
    m.retain(|k, _| !listed("learned_keys", k));
    m.extend(old.into_iter().filter(|(k, _)| listed("learned_keys", k)));
    write(&m, Some(account))
}
