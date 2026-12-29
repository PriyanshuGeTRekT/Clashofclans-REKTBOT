//! `bot.config`: small things the program remembers next to the settings. Every part keeps its own entry.
use core3::paths;
use serde_json::{Map, Value};
use std::sync::Mutex;

pub fn read() -> Map<String, Value> {
    let text = std::fs::read_to_string(paths::data("bot.config")).unwrap_or_default();
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn part(name: &str) -> Map<String, Value> {
    read().get(name).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Change entries of one part; everything else in the file stays.
pub fn change(name: &str, new: impl IntoIterator<Item = (String, Value)>) -> std::io::Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read();
    let mut mine = part(name);
    mine.extend(new);
    all.insert(name.into(), mine.into());
    paths::write_whole(&paths::data("bot.config"), serde_json::to_string_pretty(&all)?.as_bytes())
}
