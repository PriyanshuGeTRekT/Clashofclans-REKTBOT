//! What the page can ask for. The same for the window and for a browser, except what only makes sense at the computer.
use crate::{accounts, app::App, autostart, lists, run, words};
use core3::{config, log, paths, say};
use host::devices;
use serde_json::{json, Map, Value};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From {
    Window,
    Web,
}

type Answer = Result<Value, String>;

/// Shown instead of a password or a token; sent back unchanged it means "keep it".
const HIDDEN: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

pub fn secret(key: &str) -> bool {
    ["TOKEN", "PASSWORD", "WEBHOOK"].iter().any(|w| key.contains(w))
}

pub fn ask(app: &Arc<App>, what: &str, body: &Value, from: From) -> Answer {
    let web = from == From::Web;
    let text = |k: &str| body[k].as_str().unwrap_or_default();
    let account = body["account"].as_str().filter(|a| !a.is_empty());
    if account.is_some_and(|a| !host::accounts::all().iter().any(|n| n.0 == a)) {
        return Err("This account is not in the list any more.".into());
    }
    match what {
        "hello" => hello(app, web),
        "values" => Ok(values(app, account, web)),
        "set" => set(app, &body["values"], account, web),
        "unown" => {
            let key = text("key");
            let main = config::load(None).get(key);
            config::change(key, main, account).map_err(|e| e.to_string())?;
            took_effect(app, account);
            Ok(values(app, account, web))
        }
        "start" => run::start(app).map(|_| Value::Null),
        "stop" => {
            run::stop(app);
            Ok(Value::Null)
        }
        "pause" | "resume" => {
            app.ctl.pause(what == "pause");
            app.changed();
            Ok(Value::Null)
        }
        "answer" => {
            app.answer(body["yes"] == true);
            Ok(Value::Null)
        }
        "recovery" => {
            app.ctl.pause(false);
            app.ctl.ask_recovery();
            Ok(Value::Null)
        }
        "visible" => {
            app.visible(body["id"].as_u64().unwrap_or(0), body["on"] == true, body["live"] == true);
            Ok(Value::Null)
        }
        "prefs" => {
            let mut new = body.as_object().cloned().unwrap_or_default();
            if web {
                new.retain(|k, _| !matches!(k.as_str(), "tray" | "autostart"));
            }
            if let Some(on) = new.get("autostart").and_then(Value::as_bool) {
                autostart::set(on)?;
            }
            app.prefs.change(&new).map_err(|e| e.to_string())?;
            app.settings_changed();
            app.changed();
            Ok(Value::Null)
        }
        "words" => Ok(words::of(text("language"))),
        "list" => lists::of(text("key")).ok_or_else(|| "There is no list for this.".into()),
        "goal" => {
            let c = config::load(account);
            let p = smart::goals::read(text("text"), &c);
            Ok(json!({ "changes": p.changes.iter().map(|c| json!({ "key": c.key, "value": c.value })).collect::<Vec<_>>(), "summary": p.summary, "unknown": [] }))
        }
        "order" => {
            accounts::order(&body["accounts"])?;
            app.changed();
            Ok(Value::Null)
        }
        "rename" | "forget" => {
            if app.active() {
                return Err("Stop the bot first.".into());
            }
            if what == "rename" { accounts::rename(text("from"), text("to"))? } else { accounts::forget()? }
            app.changed();
            Ok(accounts::list())
        }
        "find" => Ok(devices::scan().iter().filter(|d| d.port.is_some()).map(|d| json!({
            "name": d.label, "address": d.serial, "host": d.host, "port": d.port, "kind": d.kind.key() })).collect()),
        "check" => {
            if app.active() {
                return Err("The bot is running: everything answers.".into());
            }
            let list = run::check(app);
            app.inner().checks = list.clone();
            app.changed();
            Ok(list)
        }
        "fix" => fix(app, text("what"), web),
        "forgetzoom" => {
            let _ = std::fs::remove_file(paths::data("logs/zoom_calibration.json"));
            Ok(Value::Null)
        }
        "community" => {
            app.community().set_enabled(body["on"] == true).map_err(|e| e.to_string())?;
            app.changed();
            Ok(Value::Null)
        }
        "site" => {
            let (w, on) = (app.website(), body["on"] == true);
            match text("do") {
                "connect" => w.connect()?,
                "leave" => w.leave(),
                "control" => w.allow(Some(on), None),
                "spend" => w.allow(None, Some(on)),
                _ => return Err("The program does not know this request.".into()),
            }
            Ok(w.show())
        }
        "report" => crate::report::ask(app, body, web),
        "lookup" => crate::updates::look(app, true),
        "update" => crate::updates::install(app).map(|_| Value::Null),
        "daily" => crate::updates::daily(body["on"] == true).map(|_| Value::Null),
        "undo" => crate::updates::undo(app).map(|_| Value::Null),
        "open" => match text("what") {
            "site" => go(&app.website().page().ok_or("There is no website yet.")?, web),
            what => open(what, web),
        },
        _ => Err("The program does not know this request.".into()),
    }
}

fn hello(app: &Arc<App>, web: bool) -> Answer {
    let mut all = json!({
        "state": app.state(), "catalogue": config::catalogue(), "jobs": serde_json::from_str::<Value>(include_str!("../../../ui/jobs.json")).expect("jobs.json"),
        "now": chrono::Utc::now().timestamp_millis() as f64 / 1000.0, "log": log::recent(1500),
        "words": words::of(&app.prefs.text("language")), "updates": crate::updates::choices(), "welcome": !web && !app.prefs.on("welcomed"),
    });
    let v = values(app, None, web);
    all["values"] = v["values"].clone();
    all["own"] = v["own"].clone();
    Ok(all)
}

fn values(app: &App, account: Option<&str>, web: bool) -> Value {
    let mut v = app.values(account);
    if let Some(m) = v["values"].as_object_mut().filter(|_| web) {
        m.iter_mut().filter(|(k, v)| secret(k) && v.as_str().is_some_and(|s| !s.is_empty())).for_each(|(_, v)| *v = HIDDEN.into());
    }
    v
}

/// Only settings that exist, with a value of the right kind and inside the limits.
fn fitting(key: &str, v: &Value) -> Option<Value> {
    let s = config::setting(key)?;
    let limits = |x: f64| x.max(s["min"].as_f64().unwrap_or(f64::MIN)).min(s["max"].as_f64().unwrap_or(f64::MAX));
    match s["kind"].as_str()? {
        "bool" => v.as_bool().map(Value::from),
        "int" => v.as_f64().map(|x| Value::from(limits(x) as i64)),
        "float" => v.as_f64().map(|x| Value::from(limits(x))),
        "choice" => match s["choices"].as_array() {
            Some(all) => all.iter().any(|c| c[0] == *v).then(|| v.clone()),
            None => (v.is_string() || v.is_null()).then(|| v.clone()),
        },
        _ => v.as_str().filter(|t| t.len() <= 4000).map(Value::from),
    }
}

fn set(app: &Arc<App>, new: &Value, account: Option<&str>, web: bool) -> Answer {
    let new = new.as_object().ok_or("Nothing to save.")?;
    let mut good = Map::new();
    for (k, v) in new {
        if secret(k) && v == HIDDEN {
            continue;
        }
        good.insert(k.clone(), fitting(k, v).ok_or_else(|| format!("{k} cannot be set to this value."))?);
    }
    // who switches a job off does not want "Only" this job any more
    for (job, only) in [("BB_ATTACKS_ENABLED", "BB_ONLY"), ("DONATE_ENABLED", "DONATE_ONLY"), ("CLAN_GAMES", "CG_ONLY")] {
        if good.get(job) == Some(&json!(false)) && !good.contains_key(only) && config::load(account).on(only) {
            good.insert(only.into(), json!(false));
        }
    }
    for (k, v) in &good {
        config::change(k, v.clone(), account).map_err(|e| format!("The settings could not be saved: {e}"))?;
    }
    if good.contains_key("SMART_DISCORD_WEBHOOK") {
        app.remote().discord_test(&config::load(None));
    }
    took_effect(app, account);
    Ok(values(app, account, web))
}

/// The running bot and everything around it follow the settings at once.
pub fn took_effect(app: &Arc<App>, account: Option<&str>) {
    if let Some(b) = app.bot() {
        b.set_cfg(config::load(b.account().as_deref()));
    }
    app.settings_changed();
    app.tell("values", &values(app, account, true));
    app.changed();
}

fn fix(app: &Arc<App>, what: &str, web: bool) -> Answer {
    match what {
        // where the text reader comes from stands in the guide of this system
        "reader" => return go(&reader_guide(), web),
        "emulator" => run::open_emulator(app)?,
        "screen" => run::fix_screen(app)?,
        "game" => run::open_game(app)?,
        _ => return Err("There is nothing to do for this.".into()),
    }
    Ok(Value::Null)
}

const PLACES: &[(&str, &str)] = &[
    ("help", "https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT#readme"),
    ("discord", "https://discord.gg/AA4f52nqcj"),
    ("coffee", "https://buymeacoffee.com/priyanshupa"),
    ("support", "https://clashrektbot.com/support"),
    ("github", "https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT"),
    ("slint", "https://slint.dev"),
    ("releases", "https://github.com/PriyanshuGeTRekT/Clashofclans-REKTBOT/releases"),
];

fn reader_guide() -> String {
    let page = if cfg!(windows) { "not-working" } else if cfg!(target_os = "macos") { "mac#account-names" } else { "linux" };
    core3::site::address().map_or(PLACES[0].1.to_string(), |site| format!("{site}/guides/{page}"))
}

/// A page in the browser: here, or in the one that asks.
pub(crate) fn go(url: &str, web: bool) -> Answer {
    if web {
        return Ok(json!({ "url": url }));
    }
    open::that_detached(url).map(|_| Value::Null).map_err(|e| {
        say!("[WINDOW] The browser did not open ({e}). The address: {url}");
        "The browser did not open. The address is in the log.".to_string()
    })
}

fn open(what: &str, web: bool) -> Answer {
    let ours = match what {
        "help" => Some("guides"),
        "releases" => Some("changelog"),
        _ => None,
    };
    if let (Some(page), Some(site)) = (ours, core3::site::address()) {
        return go(&format!("{site}/{page}"), web);
    }
    if let Some((_, url)) = PLACES.iter().find(|p| p.0 == what) {
        return go(url, web);
    }
    if web {
        return Err("This opens at the computer only.".into());
    }
    let path = match what {
        "logs" => {
            let dir = paths::data("logs");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            dir
        }
        "replay" => smart::events::latest().ok_or("Nothing was recorded yet. Switch on Session replay first.")?,
        _ => return Err("There is nothing to open.".into()),
    };
    open::that_detached(path).map(|_| Value::Null).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings are one file: tests that change them take turns. Their folder is chosen first, or another test
    /// chooses it in the middle.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn only_values_that_fit() {
        assert_eq!(fitting("ATTACK_MIN_GOLD", &json!(-5)), Some(json!(0)));
        assert_eq!(fitting("COLLECT_RESOURCES", &json!("yes")), None);
        assert_eq!(fitting("NOT_A_SETTING", &json!(1)), None);
        assert_eq!(fitting("SMART_WEB_PORT", &json!(80)), Some(json!(1024)));
        assert!(fitting("EMULATOR_SELECTION", &json!("a toaster")).is_none());
        assert!(secret("SMART_TELEGRAM_TOKEN") && secret("SMART_DISCORD_WEBHOOK") && !secret("SMART_WEB_PORT"));
    }

    #[test]
    fn a_job_that_is_switched_off_is_not_the_only_one() {
        let _one = ONE.lock();
        core3::testing::use_repo();
        let app = App::new();
        let set = |v: Value| ask(&app, "set", &json!({ "values": v }), From::Window).unwrap()["values"].clone();
        for (job, only) in [("BB_ATTACKS_ENABLED", "BB_ONLY"), ("DONATE_ENABLED", "DONATE_ONLY"), ("CLAN_GAMES", "CG_ONLY")] {
            assert_eq!(set(json!({ job: true, only: true }))[only], true);
            assert_eq!(set(json!({ "ATTACK_MIN_GOLD": 5 }))[only], true);
            let v = set(json!({ job: false }));
            assert!(v[job] == false && v[only] == false, "{only}");
        }
    }

    /// Everything the window can choose, switch or type is saved by the program and comes back the same.
    #[test]
    fn what_the_window_offers_can_be_saved() {
        let _one = ONE.lock();
        core3::testing::use_repo();
        let app = App::new();
        let hello = ask(&app, "hello", &json!({}), From::Window).unwrap();
        let mut d = ::window::data::Data {
            s: hello["state"].clone(), c: hello["catalogue"].clone(), j: hello["jobs"].clone(), v: hello["values"].as_object().unwrap().clone(), ..Default::default()
        };
        let mut wrong = vec![];
        let mut save = |key: &str, v: Value| match ask(&app, "set", &json!({ "values": { key: v } }), From::Window) {
            Ok(r) if r["values"][key] == v || r["values"][key].as_f64().is_some() && r["values"][key].as_f64() == v.as_f64() => {}
            Ok(r) => wrong.push(format!("{key}: {v} became {}", r["values"][key])),
            Err(e) => wrong.push(format!("{key}: {v}: {e}")),
        };
        for s in hello["catalogue"]["settings"].as_array().unwrap() {
            let key = s["key"].as_str().unwrap();
            let old = hello["values"][key].clone();
            let all = d.options(key);
            if !all.is_empty() {
                all.into_iter().for_each(|(v, _)| save(key, v));
            } else {
                match s["kind"].as_str().unwrap() {
                    "bool" => [true, false].iter().for_each(|b| save(key, json!(b))),
                    "int" | "float" => ["min", "max"].iter().filter(|e| s[**e].is_number()).for_each(|e| save(key, s[*e].clone())),
                    _ if secret(key) => {}
                    _ => save(key, json!("something")),
                }
            }
            save(key, old);
        }
        // "Only attacks" and the others
        for (focus, _) in d.options("focus") {
            let mut new: Map<String, Value> = d.j["focus_keys"].as_array().unwrap().iter().map(|k| (k.as_str().unwrap().to_string(), json!(false))).collect();
            new.extend(d.j["focus"].as_array().unwrap().iter().find(|f| f[0] == focus).unwrap()[3].as_object().unwrap().clone());
            let r = ask(&app, "set", &json!({ "values": new }), From::Window).unwrap();
            d.v = r["values"].as_object().unwrap().clone();
            assert_eq!(json!(d.focus()), focus);
        }
        ask(&app, "set", &json!({ "values": { "CG_ONLY": false, "CLAN_GAMES": hello["values"]["CLAN_GAMES"] } }), From::Window).unwrap();
        // how the window looks
        for key in ["language", "theme", "scale"] {
            for (v, _) in d.options(&format!("p:{key}")) {
                ask(&app, "prefs", &json!({ key: v }), From::Window).unwrap();
                let now = app.prefs.all()[key].clone();
                if now != v && now.as_f64() != v.as_f64() { wrong.push(format!("{key}: {v}")) }
            }
        }
        // every window to tick things in has something in it
        for g in hello["jobs"]["jobs"].as_array().unwrap() {
            let text = g.to_string();
            for s in hello["catalogue"]["settings"].as_array().unwrap().iter().filter_map(|s| s["key"].as_str()).filter(|k| text.contains(&format!("\"{k}\""))) {
                if s.contains("_PICK") || s.contains("_LEVELS") || matches!(s, "SUPER_TROOPS" | "DONATE_TROOPS") {
                    let l = ask(&app, "list", &json!({ "key": s }), From::Window).unwrap_or_default();
                    if l["groups"].as_array().is_none_or(|g| g.is_empty() || g.iter().any(|g| g[1].as_array().is_none_or(|a| a.is_empty()))) { wrong.push(format!("{s}: nothing to tick")) }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
