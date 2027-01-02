//! What the buttons, switches and keys do.
use crate::data::{clamp, list, read_number, Data};
use crate::made::App;
use crate::{Dialog, View};
use serde_json::{json, Map, Value};
use slint::platform::Key;
use slint::{ComponentHandle, SharedString, TimerMode};
use std::time::Duration;

/// Things being ticked in a "Choose" window.
pub struct Pick {
    pub key: String,
    pub list: Value,
    /// name and how many, in the order they were ticked
    now: Vec<(String, String)>,
    pub search: String,
    /// names that are not in the list, typed by hand
    pub other: String,
}

impl Pick {
    fn new(d: &Data, key: &str, list: Value) -> Pick {
        let now: Vec<(String, String)> = d.names(key).iter().map(|x| {
            let (a, b) = x.split_once(':').unwrap_or((x, "1"));
            (a.trim().to_string(), b.trim().to_string())
        }).collect();
        let mut p = Pick { key: key.into(), list, now, search: String::new(), other: String::new() };
        let known = p.known();
        p.other = p.now.iter().filter(|n| !known.contains(&n.0)).map(|n| n.0.clone()).collect::<Vec<_>>().join(", ");
        p
    }

    pub fn known(&self) -> Vec<String> {
        list(&self.list["groups"]).flat_map(|g| list(&g[1])).filter_map(|x| x["name"].as_str().map(String::from)).collect()
    }

    pub fn counts(&self) -> bool {
        self.key == "DONATE_TROOPS"
    }

    pub fn hint(&self) -> &'static str {
        match self.key.as_str() {
            "DONATE_TROOPS" => "Click again for more of it.",
            "SUPER_TROOPS" => "Choose up to two.",
            "RAID_MEDALS_PICK" => "Nothing ticked means nothing is bought.",
            _ => "Nothing ticked means everything.",
        }
    }

    pub fn chosen(&self, name: &str) -> Option<&str> {
        self.now.iter().find(|n| n.0 == name).map(|n| n.1.as_str())
    }

    fn click(&mut self, name: &str) {
        let at = self.now.iter().position(|n| n.0 == name);
        if self.counts() {
            let next = match at.map(|i| self.now[i].1.as_str()) {
                None => "1",
                Some("1") => "2",
                Some("2") => "3",
                Some("3") => "5",
                Some("5") => "10",
                Some("10") => "max",
                _ => "",
            };
            match at {
                Some(i) if next.is_empty() => { self.now.remove(i); }
                Some(i) => self.now[i].1 = next.into(),
                None => self.now.push((name.into(), next.into())),
            }
        } else if let Some(i) = at {
            self.now.remove(i);
        } else {
            if self.key == "SUPER_TROOPS" && self.now.len() >= 2 {
                self.now.remove(0);
            }
            self.now.push((name.into(), "1".into()));
        }
    }

    /// The value to save: in the order of the list, then what was typed by hand.
    fn value(&self) -> String {
        let known = self.known();
        let ticked = known.iter().filter_map(|k| self.chosen(k).map(|c| if self.counts() { format!("{k}:{c}") } else { k.clone() }));
        let kept = |n: &str| if self.counts() { self.chosen(n).map_or(n.to_string(), |c| format!("{n}:{c}")) } else { n.to_string() };
        ticked.chain(self.other.split(',').map(str::trim).filter(|x| !x.is_empty()).map(kept)).collect::<Vec<_>>().join(", ")
    }
}

/// A report that is being written.
pub struct Report {
    pub kind: String,
    pub title: String,
    pub text: String,
    pub contact: String,
    pub log: bool,
    /// (number, name, ticked): the pictures the program offers
    pub shots: Vec<(String, String, bool)>,
    pub looking: bool,
    pub busy: bool,
    pub note: String,
}

impl Default for Report {
    fn default() -> Report {
        Report { kind: "bug".into(), title: String::new(), text: String::new(), contact: String::new(), log: true, shots: vec![], looking: false, busy: false, note: String::new() }
    }
}

const MOST_SHOTS: usize = 4;

/// Where the slider of a number begins and ends, and its steps. No end above the beginning: there is no slider.
/// A higher number can always be typed.
pub(crate) fn ends(key: &str, set: &Value) -> (f64, f64, f64) {
    let f = |k: &str| set[k].as_f64();
    let (lo, step) = (f("min").unwrap_or(0.0), f("step").filter(|s| *s > 0.0).unwrap_or(1.0));
    match key {
        "ATTACK_MIN_GOLD" | "ATTACK_MIN_ELIXIR" => (lo, 2_000_000.0, 50_000.0),
        "ATTACK_MIN_DARK" => (lo, 20_000.0, 500.0),
        _ => {
            let hi = f("max").unwrap_or(lo);
            (lo, if key != "VILLAGE_COUNT" && (10.0..=180.0).contains(&((hi - lo) / step)) { hi } else { lo }, step)
        }
    }
}

const PAGES: [&str; 5] = ["home", "jobs", "accounts", "activity", "settings"];
const SIZES: [f64; 5] = [0.9, 1.0, 1.15, 1.3, 1.5];

impl View {
    fn go(&self, page: &str) {
        self.commit();
        self.flush();
        self.ui.invoke_rest();
        let leave = {
            let mut h = self.h.borrow_mut();
            h.page = page.into();
            if page != "jobs" {
                h.job = None;
            }
            page != "jobs" && self.d.borrow().account.is_some()
        };
        if leave {
            self.scope(None); // the other pages are about the main settings
        }
        self.room();
        self.log_again();
        self.tell();
    }

    fn plain(&self, what: &'static str) {
        self.ask(what, json!({}), |v, r| if let Err(e) = r { v.fail(e) });
    }

    pub(crate) fn act(&self, what: &str, arg: &str) {
        match what {
            "go" => return self.go(arg),
            "go-settings" => return self.go("settings"),
            "start" => {
                self.d.borrow_mut().s["phase"] = "starting".into();
                self.ask("start", json!({}), |v, r| if let Err(e) = r {
                    v.d.borrow_mut().s["phase"] = "stopped".into();
                    v.fail(e);
                    v.show();
                });
            }
            "stop" => self.plain("stop"),
            "pause" => self.plain("pause"),
            "resume" => self.plain("resume"),
            "recovery" => self.plain("recovery"),
            "advanced" => return self.set_pref("advanced", true.into()),
            "tab" => {
                self.h.borrow_mut().tab = arg.into();
                self.log_again();
            }
            "job" => {
                self.flush();
                self.ui.invoke_rest();
                self.h.borrow_mut().job = Some(arg.into());
            }
            "focus" => {
                let mut new = Map::new();
                {
                    let d = self.d.borrow();
                    new.extend(list(&d.j["focus_keys"]).filter_map(|k| Some((k.as_str()?.to_string(), json!(false)))));
                    new.extend(list(&d.j["focus"]).find(|f| f[0] == arg).and_then(|f| f[3].as_object().cloned()).unwrap_or_default());
                }
                return self.save(new);
            }
            "plan" if arg == "lootmax" => return self.save_one("LOOTMAX_ENABLED", true.into()),
            "plan" => return self.save(Map::from_iter([("LOOTMAX_ENABLED".to_string(), json!(false)), ("SELECTED_ATTACK_STRATEGY".to_string(), json!(arg))])),
            "unown" => {
                let account = self.d.borrow().account.clone();
                self.ask("unown", json!({ "key": arg, "account": account }), |v, r| {
                    match r {
                        Ok(r) => v.take(&r),
                        Err(e) => v.fail(e),
                    }
                    v.show();
                });
            }
            "live" => {
                {
                    let mut h = self.h.borrow_mut();
                    h.live = !h.live;
                }
                self.tell();
            }
            "pick" => return self.pick(arg),
            "tile" => {
                if let Some(Dialog::Pick(p)) = &mut self.h.borrow_mut().dialog {
                    p.click(arg);
                }
            }
            "clear" => {
                if let Some(Dialog::Pick(p)) = &mut self.h.borrow_mut().dialog {
                    p.now.clear();
                    p.other.clear();
                }
            }
            "close" => {
                self.h.borrow_mut().dialog = None;
                self.ui.invoke_rest();
            }
            "yes" => return self.yes(),
            "report" => return self.report(),
            "report-kind" => {
                let r = &mut self.h.borrow_mut().report;
                r.kind = arg.into();
                // an idea needs no log
                r.log = arg == "bug";
            }
            "report-shot" => {
                let mut h = self.h.borrow_mut();
                let room = h.report.shots.iter().filter(|s| s.2).count() < MOST_SHOTS;
                if let Some(s) = h.report.shots.iter_mut().find(|s| s.0 == arg) {
                    s.2 = !s.2 && room;
                }
            }
            "report-read" => self.ask("report", json!({ "do": "log" }), |v, r| if let Err(e) = r { v.fail(e) }),
            "report-add" => self.ask("files", json!({}), |v, r| {
                match r {
                    Ok(l) => {
                        let mut h = v.h.borrow_mut();
                        for p in list(&l) {
                            let room = h.report.shots.iter().filter(|s| s.2).count() < MOST_SHOTS;
                            h.report.shots.push((p["id"].as_str().unwrap_or_default().into(), p["name"].as_str().unwrap_or_default().into(), room));
                        }
                    }
                    Err(e) => v.fail(e),
                }
                v.show();
            }),
            "rename" => self.h.borrow_mut().dialog = Some(Dialog::Rename { from: arg.into(), to: arg.into() }),
            "forget" => self.h.borrow_mut().dialog = Some(Dialog::Sure("forget")),
            "undo" => self.h.borrow_mut().dialog = Some(Dialog::Sure("undo")),
            "ownset" => {
                self.go("jobs");
                return self.scope(Some(arg.into()));
            }
            "up" => return self.swap(arg, -1),
            "down" => return self.swap(arg, 1),
            "copylog" => {
                let text = {
                    let (d, h) = (self.d.borrow(), self.h.borrow());
                    d.log.iter().filter(|l| Data::seen(l, &h.filter, &h.look)).cloned().collect::<Vec<_>>().join("\n")
                };
                self.ui.invoke_copy(text.into());
                self.say("Copied");
            }
            "site" => {
                if arg == "connect" {
                    self.say("Looking…"); // the website may take seconds to answer
                }
                self.ask_site(json!({ "do": arg }))
            }
            "copycode" => {
                let code = self.d.borrow().s["site"]["code"].as_str().unwrap_or_default().to_string();
                self.ui.invoke_copy(code.into());
                self.say("Copied");
            }
            "open" => self.ask("open", json!({ "what": arg }), |v, r| if let Err(e) = r { v.fail(e) }),
            "check" => {
                self.h.borrow_mut().checks = Some(json!([{ "name": "Looking…" }]));
                self.ask("check", json!({}), |v, r| {
                    let new = match r {
                        Ok(r) => Some(r),
                        Err(e) => {
                            v.fail(e);
                            None
                        }
                    };
                    v.h.borrow_mut().checks = new;
                    v.show();
                });
            }
            "find" => {
                self.say("Looking…");
                self.ask("find", json!({}), |v, r| {
                    match r {
                        Ok(r) => v.h.borrow_mut().found = Some(list(&r).cloned().collect()),
                        Err(e) => v.fail(e),
                    }
                    v.show();
                });
            }
            "use" => {
                let found = self.h.borrow_mut().found.take();
                if let Some(f) = found.iter().flatten().find(|f| f["address"] == arg) {
                    let kind = f["kind"].as_str().filter(|k| !k.is_empty()).unwrap_or("other");
                    let port = f["port"].as_i64().map(|p| p.to_string()).or(f["port"].as_str().map(String::from)).unwrap_or_default();
                    self.save(Map::from_iter([("EMULATOR_SELECTION".to_string(), json!(kind)), ("EMULATOR_IP".to_string(), f["host"].clone()), ("EMULATOR_PORT".to_string(), json!(port))]));
                    return self.act("check", "");
                }
            }
            "fix" => {
                let word = if matches!(arg, "emulator" | "game") { "Starting" } else { "Looking…" };
                self.h.borrow_mut().checks = Some(json!([{ "name": word }]));
                self.ask("fix", json!({ "what": arg }), |v, r| {
                    if let Err(e) = r {
                        v.fail(e);
                    }
                    v.act("check", "");
                });
            }
            "answer" => self.ask("answer", json!({ "yes": !arg.is_empty() }), |v, r| if let Err(e) = r { v.fail(e) }),
            "update" => self.plain("update"),
            "later" => self.h.borrow_mut().later = true,
            "lookup" => self.ask("lookup", json!({}), |v, r| {
                match r {
                    Ok(u) => {
                        let newest = !u["version"].is_string();
                        v.d.borrow_mut().s["update"] = u;
                        if newest {
                            v.say("You have the newest version.");
                        }
                    }
                    Err(e) => v.fail(e),
                }
                v.show();
            }),
            "forgetzoom" => self.ask("forgetzoom", json!({}), |v, r| match r {
                Ok(_) => v.say("Done"),
                Err(e) => v.fail(e),
            }),
            "goal" => self.goal(arg),
            "step" => {
                let done = {
                    let mut h = self.h.borrow_mut();
                    h.step = (h.step + arg.parse::<i32>().unwrap_or(1)).max(0);
                    h.step > 2
                };
                if done {
                    self.set_pref("welcomed", true.into());
                    return self.go("home");
                }
            }
            _ => {}
        }
        self.show();
    }

    fn goal(&self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        self.ask("goal", json!({ "text": text }), |v, r| {
            match r {
                Ok(r) => {
                    let new: Map<String, Value> = list(&r["changes"]).filter_map(|c| Some((c["key"].as_str()?.to_string(), c["value"].clone()))).collect();
                    if new.is_empty() {
                        v.say("That was not understood. Try simpler words.");
                    } else {
                        v.h.borrow_mut().dialog = Some(Dialog::Goal(new));
                    }
                }
                Err(e) => v.fail(e),
            }
            v.show();
        });
    }

    fn pick(&self, key: &str) {
        let open = |v: &View, key: &str, l: Value| {
            let p = Pick::new(&v.d.borrow(), key, l);
            v.h.borrow_mut().dialog = Some(Dialog::Pick(p));
            v.show();
        };
        let known = self.lists.borrow().get(key).cloned();
        if let Some(l) = known {
            return open(self, key, l);
        }
        let k = key.to_string();
        self.ask("list", json!({ "key": key }), move |v, r| match r {
            Ok(l) => {
                v.lists.borrow_mut().insert(k.clone(), l.clone());
                open(v, &k, l);
            }
            Err(e) => v.fail(e),
        });
    }

    /// Open the window of the report; the program looks for pictures in the meantime.
    fn report(&self) {
        {
            let mut h = self.h.borrow_mut();
            h.dialog = Some(Dialog::Report);
            h.report.note.clear();
            if h.report.looking {
                drop(h);
                return self.show();
            }
            h.report.looking = true;
        }
        self.show();
        self.ask("report", json!({ "do": "look" }), |v, r| {
            {
                let mut h = v.h.borrow_mut();
                h.report.looking = false;
                if let Ok(r) = r {
                    h.report.shots = list(&r["pictures"]).map(|p| (p["id"].as_str().unwrap_or_default().into(), p["name"].as_str().unwrap_or_default().into(), false)).collect();
                }
            }
            v.show();
        });
    }

    fn send_report(&self) {
        let body = {
            let mut h = self.h.borrow_mut();
            let r = &mut h.report;
            if r.busy {
                return;
            }
            if r.title.trim().chars().count() < 4 || r.text.trim().chars().count() < 10 {
                r.note = "Write a title and a sentence or two about what happened.".into();
                drop(h);
                return self.show();
            }
            r.busy = true;
            r.note.clear();
            json!({ "do": "send", "kind": r.kind, "title": r.title.trim(), "text": r.text.trim(), "contact": r.contact.trim(), "log": r.log, "pictures": r.shots.iter().filter(|s| s.2).map(|s| &s.0).collect::<Vec<_>>() })
        };
        self.show();
        self.ask("report", body, |v, r| {
            match r {
                Ok(r) => {
                    let contact = std::mem::take(&mut v.h.borrow_mut().report).contact;
                    {
                        let mut h = v.h.borrow_mut();
                        h.report.contact = contact;
                        if matches!(h.dialog, Some(Dialog::Report)) {
                            h.dialog = None;
                        }
                    }
                    v.ui.invoke_rest();
                    let text = v.d.borrow().t("Thank you. Your report has the number {0}.").replace("{0}", &r["number"].to_string());
                    v.toast_now(text);
                }
                Err(e) => {
                    let mut h = v.h.borrow_mut();
                    h.report.busy = false;
                    h.report.note = e;
                }
            }
            v.show();
        });
    }

    /// The main button of the open dialog.
    fn yes(&self) {
        if matches!(self.h.borrow().dialog, Some(Dialog::Report)) {
            return self.send_report();
        }
        let dialog = self.h.borrow_mut().dialog.take();
        self.ui.invoke_rest();
        let accounts = |v: &std::rc::Rc<View>, r: Result<Value, String>| {
            match r {
                Ok(r) => v.d.borrow_mut().s["accounts"] = r,
                Err(e) => v.fail(e),
            }
            v.show();
        };
        match dialog {
            Some(Dialog::Sure("forget")) => self.ask("forget", json!({}), accounts),
            Some(Dialog::Sure(_)) => self.plain("undo"),
            Some(Dialog::Rename { from, to }) if from != to.trim() => self.ask("rename", json!({ "from": from, "to": to.trim() }), accounts),
            Some(Dialog::Goal(new)) => return self.save(new),
            Some(Dialog::Pick(p)) => return self.save_one(&p.key.clone(), p.value().into()),
            _ => {}
        }
        self.show();
    }

    fn swap(&self, at: &str, by: i64) {
        let Ok(at) = at.parse::<usize>() else { return };
        {
            let mut d = self.d.borrow_mut();
            let Some(l) = d.s["accounts"].as_array_mut() else { return };
            let to = at as i64 + by;
            if at >= l.len() || to < 0 || to as usize >= l.len() {
                return;
            }
            l.swap(at, to as usize);
        }
        self.order();
    }

    fn order(&self) {
        let all: Vec<Value> = list(&self.d.borrow().s["accounts"]).map(|a| json!([a["name"], a["enabled"]])).collect();
        self.show();
        self.ask("order", json!({ "accounts": all }), |v, r| if let Err(e) = r { v.fail(e) });
    }

    pub(crate) fn toggle(&self, key: &str, on: bool) {
        if let Some(p) = key.strip_prefix("p:") {
            return self.set_pref(p, on.into());
        }
        if let Some(i) = key.strip_prefix("play:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(a) = self.d.borrow_mut().s["accounts"].get_mut(i) {
                a["enabled"] = on.into();
            }
            return self.order();
        }
        if key == "report:log" {
            self.h.borrow_mut().report.log = on;
            return self.show();
        }
        if let Some(what) = key.strip_prefix("site:") {
            return self.ask_site(json!({ "do": what, "on": on }));
        }
        match key {
            "daily" => {
                self.d.borrow_mut().updates["daily"] = on.into();
                self.ask("daily", json!({ "on": on }), |v, r| if let Err(e) = r { v.fail(e) });
                self.show();
            }
            "community" => {
                self.ask("community", json!({ "on": on }), move |v, r| {
                    match r {
                        Ok(_) => v.d.borrow_mut().s["community"] = on.into(),
                        Err(e) => v.fail(e),
                    }
                    v.show();
                });
            }
            _ => self.save_one(key, on.into()),
        }
    }

    /// The connection to the website: the program answers with how it stands now.
    fn ask_site(&self, body: Value) {
        self.ask("site", body, |v, r| {
            match r {
                Ok(r) => v.d.borrow_mut().s["site"] = r,
                Err(e) => v.fail(e),
            }
            v.show();
        });
    }

    /// What was typed so far counts as soon as something else is used: Start after typing starts with the new number.
    pub(crate) fn commit(&self) {
        let key = self.h.borrow().draft.as_ref().map(|d| d.0.clone());
        if let Some(key) = key {
            self.enter(&key);
        }
    }

    /// The field of this setting is finished. A field that now shows another setting has nothing to say.
    pub(crate) fn enter(&self, key: &str) {
        let draft = { let mut h = self.h.borrow_mut(); if h.draft.as_ref().is_some_and(|d| d.0 == key) { h.draft.take() } else { None } };
        let Some((_, text)) = draft else { return };
        let text = text.as_str();
        let set = self.d.borrow().setting(key);
        if set["kind"] == "int" || set["kind"] == "float" {
            self.h.borrow_mut().steps.shift_remove(key);
            // the field itself shows the saved number again
            if let Some(v) = read_number(text).map(|v| clamp(&set, v)).filter(|v| *v != self.d.borrow().val(key)) {
                self.save_one(key, v);
            }
        } else if self.d.borrow().val(key) != text.trim() {
            self.save_one(key, text.trim().into());
        }
    }

    pub(crate) fn choose(&self, key: &str, i: usize) {
        let Some((v, _)) = self.d.borrow().options(key).into_iter().nth(i) else { return };
        match key {
            "account" => {
                self.ui.invoke_rest();
                self.scope(v.as_str().filter(|a| !a.is_empty()).map(String::from));
            }
            "focus" => self.act("focus", v.as_str().unwrap_or("all")),
            "filter" => {
                self.h.borrow_mut().filter = v.as_str().unwrap_or("all").into();
                self.log_again();
                self.show();
            }
            _ => match key.strip_prefix("p:") {
                Some(p) => self.set_pref(p, v),
                None => self.save_one(key, v),
            },
        }
    }

    /// + and -: the number changes at once and is saved when the clicking stops.
    pub(crate) fn step(&self, key: &str, by: f64) {
        {
            let mut d = self.d.borrow_mut();
            let set = d.setting(key);
            let size = ends(key, &set).2;
            let v = clamp(&set, ((d.num(key) / size).round() + by) * size);
            d.v.insert(key.into(), v.clone());
            self.h.borrow_mut().steps.insert(key.into(), v);
        }
        self.saved_soon();
    }

    /// The same for a number that is dragged.
    pub(crate) fn slide(&self, key: &str, to: f64) {
        {
            let mut d = self.d.borrow_mut();
            let set = d.setting(key);
            let (lo, _, size) = ends(key, &set);
            let v = clamp(&set, lo + ((to - lo) / size).round() * size);
            if v.as_f64() == Some(d.num(key)) {
                return;
            }
            d.v.insert(key.into(), v.clone());
            self.h.borrow_mut().steps.insert(key.into(), v);
        }
        self.saved_soon();
    }

    fn saved_soon(&self) {
        self.show();
        let me = self.me.clone();
        self.stepping.start(TimerMode::SingleShot, Duration::from_millis(600), move || if let Some(v) = me.upgrade() { v.flush() });
    }

    pub(crate) fn flush(&self) {
        self.stepping.stop();
        let steps = std::mem::take(&mut self.h.borrow_mut().steps);
        if !steps.is_empty() {
            self.save(steps);
        }
    }

    /// Every letter counts: searches and the fields of dialogs.
    pub(crate) fn typed(&self, what: &str, text: &str) {
        let mut h = self.h.borrow_mut();
        if let Some(key) = what.strip_prefix('=') {
            h.draft = Some((key.into(), text.into()));
            return;
        }
        match (what, &mut h.dialog) {
            ("dialog", Some(Dialog::Rename { to, .. })) => return *to = text.into(),
            ("tiles", Some(Dialog::Pick(p))) => p.search = text.into(),
            ("other", Some(Dialog::Pick(p))) => return p.other = text.into(),
            ("report-title", _) => return h.report.title = text.into(),
            ("report-text", _) => return h.report.text = text.into(),
            ("report-contact", _) => return h.report.contact = text.into(),
            ("find", _) => h.find = text.into(),
            ("look", _) => {
                h.look = text.into();
                drop(h);
                return self.log_again();
            }
            _ => return,
        }
        drop(h);
        self.show();
    }

    pub(crate) fn key(&self, text: &SharedString, ctrl: bool) -> bool {
        let is = |k: Key| *text == SharedString::from(k);
        if self.h.borrow().dialog.is_some() {
            if is(Key::Escape) {
                self.act("close", "");
            }
            return is(Key::Escape);
        }
        if self.h.borrow().page == "welcome" {
            return false;
        }
        let (active, phase) = { let d = self.d.borrow(); (d.active(), d.phase().to_string()) };
        if is(Key::F5) {
            if !active {
                self.act("start", "");
            }
        } else if is(Key::F6) {
            if active && phase != "stopping" {
                self.act(if phase == "paused" { "resume" } else { "pause" }, "");
            }
        } else if is(Key::F7) {
            if active {
                self.act("stop", "");
            }
        } else if is(Key::Escape) && !self.ui.global::<App>().get_wide() && self.h.borrow().page == "jobs" {
            self.act("job", "");
        } else if let Some(i) = text.parse::<usize>().ok().filter(|i| ctrl && (1..=5).contains(i)) {
            self.go(PAGES[i - 1]);
        } else if ctrl && matches!(text.as_str(), "+" | "=" | "-") {
            let now = self.d.borrow().s["prefs"]["scale"].as_f64().unwrap_or(1.0);
            let at = SIZES.iter().position(|s| (s - now).abs() < 0.01).unwrap_or(1) as i64 + if text == "-" { -1 } else { 1 };
            if let Some(s) = usize::try_from(at).ok().and_then(|i| SIZES.get(i)) {
                self.set_pref("scale", json!(s));
            }
        } else {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(key: &str, value: &str) -> Pick {
        let d = Data { v: Map::from_iter([(key.to_string(), json!(value))]), ..Default::default() };
        Pick::new(&d, key, json!({ "free": true, "groups": [["", [{ "name": "king" }, { "name": "queen" }, { "name": "cannon" }]]] }))
    }

    #[test]
    fn ticked_things_keep_the_order_of_the_list_and_what_was_typed() {
        let mut p = pick("UPGRADE_PICK_BUILDINGS", "cannon, my wall");
        assert_eq!(p.other, "my wall");
        p.click("king");
        assert_eq!(p.value(), "king, cannon, my wall");
        p.click("cannon");
        assert_eq!(p.value(), "king, my wall");
    }

    #[test]
    fn how_many_of_a_troop() {
        let mut p = pick("DONATE_TROOPS", "queen:5");
        p.click("queen");
        assert_eq!(p.value(), "queen:10");
        p.click("queen");
        assert_eq!(p.value(), "queen:max");
        p.click("queen");
        assert_eq!(p.value(), "");
        assert_eq!(pick("DONATE_TROOPS", "golem:3").value(), "golem:3");
    }

    #[test]
    fn two_super_troops_at_most() {
        let mut p = pick("SUPER_TROOPS", "king, queen");
        p.click("cannon");
        assert_eq!(p.value(), "queen, cannon");
    }
}
