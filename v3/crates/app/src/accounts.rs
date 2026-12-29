//! The accounts page: which accounts are played, in which order, and what they are called.
use core3::config;
use host::accounts;
use serde_json::{json, Value};

/// [{name, enabled, own: how many settings it has for itself}]
pub fn list() -> Value {
    accounts::all().into_iter().map(|(n, on)| json!({ "name": n, "enabled": on, "own": config::own_settings(&n).len() })).collect()
}

/// [[name, played], ...]. Accounts the page did not know about stay at the end.
pub fn order(new: &Value) -> Result<(), String> {
    let old = accounts::all();
    let mut list: Vec<(String, bool)> = new.as_array().into_iter().flatten()
        .filter_map(|a| Some((a[0].as_str()?.to_string(), a[1].as_bool()?))).filter(|(n, _)| old.iter().any(|o| o.0 == *n)).collect();
    let rest: Vec<_> = old.into_iter().filter(|(n, _)| !list.iter().any(|l| l.0 == *n)).collect();
    list.extend(rest);
    accounts::save_list(&list).map_err(|e| e.to_string())
}

pub fn rename(from: &str, to: &str) -> Result<(), String> {
    accounts::rename(from, to).map(|_| ())
}

/// Remove every account and its settings.
pub fn forget() -> Result<(), String> {
    accounts::forget_all().map_err(|e| e.to_string())
}
