//! What the website gets to see of this bot, and what it may ask of it. The connection itself is `smart::cloud`.
use crate::app::{App, Phase};
use core3::config;
use serde_json::{json, Value};
use smart::cloud::{Desk, Order};
use smart::remote::Command;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, OnceLock, Weak};

pub struct Website(pub Weak<App>);

const GONE: &str = "The program is closing.";

/// The jobs that have a switch.
fn jobs() -> &'static [Value] {
    static ALL: OnceLock<Vec<Value>> = OnceLock::new();
    ALL.get_or_init(|| {
        let all: Value = serde_json::from_str(include_str!("../../../ui/jobs.json")).expect("jobs.json");
        all["jobs"].as_array().into_iter().flatten().filter(|j| j["master"].is_string()).cloned().collect()
    })
}

fn emulator(c: &config::Config) -> String {
    let now = c.get("EMULATOR_SELECTION");
    config::setting("EMULATOR_SELECTION").and_then(|s| s["choices"].as_array()?.iter().find(|x| x[0] == now)?[1].as_str().map(String::from)).unwrap_or_default()
}

impl Website {
    fn app(&self) -> Option<Arc<App>> {
        self.0.upgrade().filter(|a| !a.quitting.load(SeqCst))
    }
}

impl Desk for Website {
    fn state(&self, spend: bool) -> Value {
        let Some(a) = self.app() else { return json!({ "phase": "stopped" }) };
        let mut s = a.state();
        let c = config::load(s["account"].as_str().filter(|n| host::accounts::all().iter().any(|x| x.0 == **n)));
        let groups: Value = json!({ "fight": "Fights", "village": "Village", "clan": "Clan", "time": "Time and safety" });
        let list: Vec<Value> = jobs().iter().map(|j| {
            let on = c.on(j["master"].as_str().unwrap_or_default());
            json!({ "id": j["id"], "title": j["title"], "about": j["about"], "group": groups[j["group"].as_str().unwrap_or_default()], "on": on,
                "may": on || spend || j["spends"].is_null(), "next": s["next"][j["id"].as_str().unwrap_or_default()] })
        }).collect();
        // an ordered break begins after the battle
        let held = ["running", "resting"].contains(&s["phase"].as_str().unwrap_or_default()) && a.ctl.hold() > host::sys::now();
        if held {
            s["until"] = a.ctl.hold().into();
        }
        let played = a.bot().is_some() || s["stats"]["attacks"].as_i64().unwrap_or(0) > 0;
        json!({
            "phase": s["phase"], "doing": s["doing"], "problem": s["problem"], "until": s["until"], "held": held, "account": s["account"], "emulator": emulator(&c),
            "stats": if played { s["stats"].take() } else { Value::Null }, "builders": s["builders"], "jobs": list,
        })
    }

    fn battles(&self, since: f64) -> Vec<Value> {
        let Some(a) = self.app() else { return vec![] };
        // the newest is the first in the program
        let all: Vec<Value> = a.inner().battles.iter().rev().filter(|b| b["at"].as_f64().is_some_and(|t| t > since)).cloned().collect();
        all.into_iter().map(|b| json!({ "at": b["at"], "stars": b["stars"], "won": b["won"], "kind": b["kind"], "townhall": b["townhall"] })).collect()
    }

    fn look(&self, on: bool) {
        if let Some(a) = self.app() {
            a.website_looks(on);
        }
    }

    fn picture(&self, known: u64) -> Option<(u64, Vec<u8>)> {
        self.app()?.live_numbered(known)
    }

    fn obey(&self, order: &Order, spend: bool) -> Result<(), String> {
        let a = self.app().ok_or(GONE)?;
        let on = matches!(a.phase(), Phase::Starting | Phase::Running);
        match order {
            Order::Do(Command::Start) if a.active() => Err("The bot is running already.".into()),
            Order::Do(Command::Start) => crate::run::start(&a),
            Order::Do(Command::Stop) if a.phase() == Phase::Stopping => Ok(()),
            Order::Job { id, on } => {
                let j = jobs().iter().find(|j| j["id"] == *id.as_str()).ok_or("This version of the bot does not have this job.")?;
                let key = j["master"].as_str().unwrap_or_default();
                let now = a.bot().and_then(|b| b.account());
                // an account with a value of its own: that one counts for it
                let own = now.as_deref().filter(|n| config::own_settings(n).iter().any(|s| s.0 == key));
                if *on && !spend && !j["spends"].is_null() && !config::load(own).on(key) {
                    return Err("This job spends something. It can only be switched on at the computer.".into());
                }
                config::change(key, (*on).into(), own).map_err(|e| format!("The settings could not be saved: {e}"))?;
                crate::api::took_effect(&a, own);
                Ok(())
            }
            _ if !on => Err("The bot is not running.".into()),
            Order::Do(c) => {
                match c {
                    Command::Stop => crate::run::stop(&a),
                    Command::Pause => a.ctl.pause(true),
                    Command::Resume => {
                        a.ctl.set_hold(0.0);
                        a.ctl.pause(false);
                    }
                    Command::Recover => {
                        a.ctl.pause(false);
                        a.ctl.ask_recovery();
                    }
                    Command::Start => {}
                }
                a.changed();
                Ok(())
            }
            Order::Hold(minutes) => {
                a.ctl.set_hold(if *minutes > 0.0 { host::sys::now() + minutes * 60.0 } else { 0.0 });
                a.changed();
                Ok(())
            }
        }
    }

    fn changed(&self) {
        if let Some(a) = self.app() {
            a.changed();
        }
    }
}
