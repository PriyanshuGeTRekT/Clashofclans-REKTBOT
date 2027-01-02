//! How the window looks and behaves. Kept apart from the settings of the bot.
use core3::paths;
use serde_json::{json, Map, Value};
use std::sync::Mutex;

pub struct Prefs(Mutex<Map<String, Value>>);

fn defaults() -> Value {
    json!({
        "theme": "auto", "scale": 1, "language": "en", "advanced": false, "tray": true, "autostart": false, "saver": false,
        "welcomed": false, "width": 1180, "height": 800,
    })
}

impl Prefs {
    pub fn load() -> Prefs {
        let mut all = defaults();
        let saved = std::fs::read(paths::data("window.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if let Some(Value::Object(m)) = saved {
            for (k, v) in m {
                if fits(&all[&k], &v) {
                    all[&k] = v;
                }
            }
        } else {
            // the first start: in the language of the computer
            all["language"] = crate::words::fitting(&sys_locale::get_locale().unwrap_or_default()).into();
        }
        if !paths::data("window.json").is_file() && paths::data("profiles/config.json").is_file() {
            all["welcomed"] = true.into(); // used before: no introduction
        }
        let Value::Object(m) = all else { unreachable!() };
        Prefs(Mutex::new(m))
    }

    pub fn all(&self) -> Value {
        Value::Object(self.0.lock().unwrap().clone())
    }

    pub fn on(&self, key: &str) -> bool {
        self.0.lock().unwrap().get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn text(&self, key: &str) -> String {
        self.0.lock().unwrap().get(key).and_then(Value::as_str).unwrap_or_default().to_string()
    }

    pub fn num(&self, key: &str) -> f64 {
        self.0.lock().unwrap().get(key).and_then(Value::as_f64).unwrap_or(0.0)
    }

    /// Take over the values that exist and have the right kind.
    pub fn change(&self, new: &Map<String, Value>) -> std::io::Result<()> {
        let mut m = self.0.lock().unwrap();
        for (k, v) in new {
            if m.get(k).is_some_and(|old| fits(old, v)) {
                m.insert(k.clone(), v.clone());
            }
        }
        paths::write_whole(&paths::data("window.json"), serde_json::to_string_pretty(&*m)?.as_bytes())
    }
}

fn fits(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Bool(_), Value::Bool(_)) | (Value::Number(_), Value::Number(_)) => true,
        (Value::String(_), Value::String(s)) => s.len() < 40,
        _ => false,
    }
}
