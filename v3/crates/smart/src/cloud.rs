//! The website: shows there what this bot is doing, and does what its owner asks for there.
//!
//! The program always calls the website, never the other way round. It asks for a code, the owner enters it in the own
//! account, and the program gets a key that can do nothing but this. The website may only send orders from the list in
//! `Order`: nothing opens a file or starts a program. What is allowed is decided here, at the computer.
use crate::{remote::Command, web};
use core3::{log, paths, say, site};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The website holds a question of ours for 25 seconds.
const LONG: u64 = 45;
const MOST_BATTLES: usize = 100;
const MOST_PICTURE: usize = 700 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Do(Command),
    /// leave the village alone for so many minutes
    Hold(f64),
    Job { id: String, on: bool },
}

/// The orders this program knows. Everything else is refused.
fn order(c: &Value) -> Option<Order> {
    Some(match c["kind"].as_str()? {
        "start" => Order::Do(Command::Start),
        "stop" => Order::Do(Command::Stop),
        "pause" => Order::Do(Command::Pause),
        "resume" => Order::Do(Command::Resume),
        "recover" => Order::Do(Command::Recover),
        "hold" => Order::Hold(c["args"]["minutes"].as_f64()?.clamp(0.0, 1440.0)),
        "job" => Order::Job { id: c["args"]["id"].as_str()?.into(), on: c["args"]["on"].as_bool()? },
        _ => return None,
    })
}

/// The program, as this part needs it. Called from a thread of its own.
pub trait Desk: Send + Sync {
    /// What the bot is doing. `spend`: jobs that spend something may be switched on from the website.
    fn state(&self, spend: bool) -> Value;
    /// The battles since this time, oldest first.
    fn battles(&self, since: f64) -> Vec<Value>;
    /// Somebody looks at the picture of the game, or nobody does any more.
    fn look(&self, on: bool);
    /// The picture as JPEG, with a number that changes when it does.
    fn picture(&self, known: u64) -> Option<(u64, Vec<u8>)>;
    fn obey(&self, order: &Order, spend: bool) -> Result<(), String>;
    /// The window has something new to show.
    fn changed(&self);
}

/// Deliberately without Debug: the token must not get into a log.
#[derive(Clone)]
struct Key {
    /// the key goes to this address and to no other
    site: String,
    token: String,
    account: String,
}

#[derive(Clone, PartialEq)]
enum Link {
    Off,
    /// the code on the screen, and the page where it is entered
    Waiting(String, String),
    On,
    Silent,
}

struct Inner {
    key: Option<Key>,
    control: bool,
    spend: bool,
    /// time of the last battle the website has
    sent: f64,
    link: Link,
    note: &'static str,
    /// counts up when a thread has to end
    turn: u64,
}

pub struct Cloud {
    desk: Arc<dyn Desk>,
    version: String,
    name: String,
    inner: Mutex<Inner>,
    wake: Condvar,
}

const NO_ANSWER: &str = "The website cannot be reached. The log says why.";

fn file() -> std::path::PathBuf {
    paths::data("website.json")
}

/// The name this computer gets on the website; it can be changed there.
fn computer() -> String {
    let named = |v: &str| std::env::var(v).ok();
    let name = named("COMPUTERNAME").or_else(|| std::fs::read_to_string("/etc/hostname").ok()).or_else(|| named("HOSTNAME")).unwrap_or_default();
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if name.is_empty() { if cfg!(target_os = "macos") { "Mac".into() } else { "My computer".into() } } else { name }
}

/// Folders in the log can hold the name of the person.
fn without_home(line: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    if home.len() < 4 { line.into() } else { line.replace(&home, "~").replace(&home.replace('\\', "/"), "~") }
}

impl Cloud {
    /// `extra`: the name of an extra bot on the same computer.
    pub fn new(desk: Arc<dyn Desk>, version: &str, extra: Option<&str>) -> Arc<Cloud> {
        let v = std::fs::read(file()).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()).unwrap_or_default();
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        let key = text("token").zip(text("site")).map(|(token, site)| Key { site, token, account: text("account").unwrap_or_default() });
        Arc::new(Cloud {
            desk, version: version.into(), name: extra.map_or(computer(), |e| format!("{}, {e}", computer())),
            inner: Mutex::new(Inner { key, control: v["control"] != false, spend: v["spend"] == true, sent: v["sent"].as_f64().unwrap_or(0.0), link: Link::Off, note: "", turn: 0 }),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, i: &Inner) {
        let k = i.key.as_ref();
        crate::save_json(&file(), &json!({ "site": k.map(|k| &k.site), "token": k.map(|k| &k.token), "account": k.map(|k| &k.account), "control": i.control, "spend": i.spend, "sent": i.sent }));
    }

    /// For the window. Null while there is no website.
    pub fn show(&self) -> Value {
        if site::address().is_none() {
            return Value::Null;
        }
        let i = self.lock();
        let (state, code, url) = match &i.link {
            Link::Waiting(c, u) => ("waiting", c.as_str(), u.as_str()),
            Link::Silent => ("silent", "", ""),
            Link::On => ("on", "", ""),
            Link::Off => (if i.key.is_some() { "on" } else { "off" }, "", ""),
        };
        json!({ "state": state, "code": code, "url": url, "account": i.key.as_ref().map(|k| &k.account), "control": i.control, "spend": i.spend, "note": i.note })
    }

    /// The page for the browser: where the code is entered, or the panel.
    pub fn page(&self) -> Option<String> {
        let site = site::address()?;
        Some(match &self.lock().link {
            Link::Waiting(_, url) => url.clone(),
            _ => format!("{site}/panel"),
        })
    }

    /// Go on where the program stopped last time.
    pub fn start(self: &Arc<Self>) {
        let mut i = self.lock();
        let here = site::address();
        if let Some(key) = i.key.clone().filter(|k| i.turn == 0 && Some(&k.site) == here.as_ref()) {
            i.turn += 1;
            let (me, turn) = (self.clone(), i.turn);
            let _ = std::thread::Builder::new().name("website".into()).spawn(move || me.stay(turn, key));
        }
    }

    /// Ask the website for a code and wait until it was entered there.
    pub fn connect(self: &Arc<Self>) -> Result<(), String> {
        let site = site::address().ok_or("There is no website yet.")?;
        let turn = {
            let mut i = self.lock();
            if i.key.is_some() || matches!(i.link, Link::Waiting(..)) {
                return Ok(());
            }
            i.turn += 1;
            i.note = "";
            i.turn
        };
        let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let v = match ask(&web::agent(15), &site, "pair", None, &json!({ "name": self.name, "os": os, "version": self.version })) {
            Ok((200, v)) => v,
            Ok((429, _)) => return self.refused(turn, "Too many tries. Wait a moment."),
            other => {
                // the reason is what helps: a firewall, a VPN and no internet look the same in the window
                say!("[WEBSITE] No code from {site} ({})", other.map_or_else(|e| e, |(s, _)| format!("HTTP {s}")));
                return self.refused(turn, NO_ANSWER);
            }
        };
        let (Some(code), Some(secret), Some(url)) = (v["code"].as_str(), v["secret"].as_str(), v["url"].as_str().filter(|u| u.starts_with(&format!("{site}/")))) else {
            say!("[WEBSITE] No code from {site} (not the answer of our website)");
            return self.refused(turn, NO_ANSWER);
        };
        let end = Instant::now() + Duration::from_secs(v["minutes"].as_u64().unwrap_or(15).clamp(1, 60) * 60);
        let every = Duration::from_secs(v["every"].as_u64().unwrap_or(3).clamp(1, 30));
        {
            let mut i = self.lock();
            if i.turn != turn {
                return Ok(()); // pressed twice, or cancelled
            }
            i.link = Link::Waiting(code.into(), url.into());
        }
        self.desk.changed();
        let (me, secret) = (self.clone(), secret.to_string());
        let _ = std::thread::Builder::new().name("website".into()).spawn(move || me.wait_for_yes(turn, site, secret, every, end));
        Ok(())
    }

    /// No code: the reason stays in the window until the next try.
    fn refused(&self, turn: u64, why: &'static str) -> Result<(), String> {
        {
            let mut i = self.lock();
            if i.turn == turn {
                i.note = why;
            }
        }
        self.desk.changed();
        Err(why.into())
    }

    fn wait_for_yes(self: Arc<Self>, turn: u64, site: String, secret: String, every: Duration, end: Instant) {
        let agent = web::agent(15);
        while self.pause(turn, every) {
            let answer = ask(&agent, &site, "pair/claim", None, &json!({ "secret": secret }));
            if let Ok((200, v)) = &answer {
                if let Some(token) = v["token"].as_str() {
                    let key = Key { site, token: token.into(), account: v["account"].as_str().unwrap_or_default().into() };
                    {
                        let mut i = self.lock();
                        if i.turn != turn {
                            drop(i);
                            let _ = ask(&agent, &key.site, "leave", Some(&key), &json!({})); // cancelled in this moment
                            return;
                        }
                        // battles from before are nobody's business
                        (i.key, i.link, i.sent) = (Some(key.clone()), Link::On, now());
                        self.save(&i);
                    }
                    say!("[WEBSITE] Connected");
                    self.desk.changed();
                    return self.stay(turn, key);
                }
            }
            if matches!(answer, Ok((410, _))) || Instant::now() > end {
                return self.end(turn, "The code is too old. Get a new one.");
            }
        }
    }

    /// Off again, when this thread is still the one that counts.
    fn end(&self, turn: u64, note: &'static str) {
        {
            let mut i = self.lock();
            if i.turn != turn {
                return;
            }
            i.turn += 1;
            // the next account has to be allowed anew
            (i.key, i.link, i.note, i.spend) = (None, Link::Off, note, false);
            self.save(&i);
        }
        self.desk.look(false);
        self.desk.changed();
    }

    /// Wait; false when this thread is not wanted any more.
    fn pause(&self, turn: u64, time: Duration) -> bool {
        let (i, end) = (self.lock(), Instant::now() + time);
        let mut i = i;
        while i.turn == turn {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            i = self.wake.wait_timeout(i, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        false
    }

    /// A report to the team, with the account when this bot is connected. Gives the number it has there.
    pub fn report(&self, body: &Value) -> Result<u64, String> {
        self.report_to(&site::address().ok_or("There is no website yet.")?, body)
    }

    #[doc(hidden)]
    pub fn report_to(&self, site: &str, body: &Value) -> Result<u64, String> {
        let key = self.lock().key.clone().filter(|k| k.site == site);
        match ask(&web::agent(90), site, "report", key.as_ref(), body) {
            Ok((200, v)) => Ok(v["number"].as_u64().unwrap_or(0)),
            Ok((400 | 429, v)) if v["error"].is_string() => Err(v["error"].as_str().unwrap_or_default().chars().take(200).collect()),
            _ => Err("The report could not be sent. Try again later, or write to us on Discord.".into()),
        }
    }

    /// Cancel the code, or cut the connection.
    pub fn leave(&self) {
        let key = {
            let mut i = self.lock();
            i.turn += 1;
            (i.link, i.note, i.spend) = (Link::Off, "", false);
            let k = i.key.take();
            self.save(&i);
            k
        };
        self.wake.notify_all();
        self.desk.look(false);
        self.desk.changed();
        if let Some(k) = key {
            say!("[WEBSITE] Disconnected");
            let _ = std::thread::Builder::new().name("goodbye".into()).spawn(move || ask(&web::agent(15), &k.site, "leave", Some(&k), &json!({})));
        }
    }

    pub fn allow(&self, control: Option<bool>, spend: Option<bool>) {
        {
            let mut i = self.lock();
            i.control = control.unwrap_or(i.control);
            i.spend = spend.unwrap_or(i.spend);
            self.save(&i);
        }
        self.desk.changed();
    }

    /// Connected: one question after the other, until the connection is cut.
    fn stay(self: Arc<Self>, turn: u64, key: Key) {
        let agent = web::agent(LONG);
        let (mut line, mut watched, mut live, mut frame, mut fails) = (log::count(), false, false, 0, 0u32);
        let (mut done, mut seen): (Vec<Value>, HashSet<String>) = Default::default();
        loop {
            let (control, spend, sent) = {
                let i = self.lock();
                if i.turn != turn {
                    return;
                }
                (i.control, i.spend, i.sent)
            };
            let mut state = self.desk.state(spend);
            state["control"] = control.into();
            let battles: Vec<Value> = self.desk.battles(sent).into_iter().take(MOST_BATTLES).collect();
            let lines = if watched {
                let (new, count) = log::since(line);
                line = count;
                new
            } else {
                vec![]
            };
            let lines: Vec<String> = lines[lines.len().saturating_sub(200)..].iter().map(|l| without_home(l)).collect();
            let asked = Instant::now();
            let body = json!({ "version": self.version, "state": state, "log": lines, "battles": battles, "done": done, "watched": watched, "live": live });
            let v = match ask(&agent, &key.site, "sync", Some(&key), &body) {
                Ok((200 | 204, v)) => v,
                Ok((401, v)) if v["error"] == "unknown_key" => {
                    say!("[WEBSITE] This computer was removed on the website");
                    return self.end(turn, "This computer was removed on the website.");
                }
                other => {
                    fails += 1;
                    if fails == 3 {
                        say!("[WEBSITE] No answer ({}). Trying again, the bot goes on", other.map_or_else(|e| e, |(s, _)| format!("HTTP {s}")));
                        self.link(turn, Link::Silent);
                        self.desk.look(false);
                        (watched, live) = (false, false);
                    }
                    // not all bots at the same moment when the website is back
                    let wait = (2f64.powi(fails.min(8) as i32) * (0.7 + fastrand::f64() * 0.6)).min(300.0);
                    if !self.pause(turn, Duration::from_secs_f64(wait)) {
                        return;
                    }
                    continue;
                }
            };
            if fails >= 3 {
                say!("[WEBSITE] Connected again");
            }
            fails = 0;
            self.link(turn, Link::On);
            done.clear();
            if let Some(last) = battles.last().and_then(|b| b["at"].as_f64()) {
                let mut i = self.lock();
                if i.turn == turn {
                    i.sent = last;
                    self.save(&i);
                }
            }
            if !v.is_object() && asked.elapsed() < Duration::from_millis(300) && !self.pause(turn, Duration::from_millis(700)) {
                return; // an empty answer at once would make this loop spin
            }
            if v.is_object() {
                let was = watched;
                (watched, live) = (v["watched"] == true, v["live"] == true);
                if watched && !was {
                    line = log::count().saturating_sub(100);
                }
                self.desk.look(live);
                for c in v["commands"].as_array().into_iter().flatten().take(20) {
                    let Some(id) = c["id"].as_str().map(String::from) else { continue };
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    let r = self.obey(turn, c);
                    done.push(json!({ "id": id, "ok": r.is_ok(), "text": r.err() }));
                }
            }
            if live {
                if let Some((n, jpeg)) = self.desk.picture(frame).filter(|(n, p)| *n != frame && p.len() <= MOST_PICTURE) {
                    frame = n;
                    let _ = web::json(agent.post(format!("{}/api/bot/picture", key.site)).header("User-Agent", "ClashRektBot").header("Authorization", format!("Bearer {}", key.token)).content_type("image/jpeg").send(&jpeg[..]), 4096);
                }
            }
        }
    }

    fn link(&self, turn: u64, new: Link) {
        let mut i = self.lock();
        if i.turn == turn && i.link != new {
            i.link = new;
            drop(i);
            self.desk.changed();
        }
    }

    fn obey(&self, turn: u64, c: &Value) -> Result<(), String> {
        let (control, spend) = {
            let i = self.lock();
            if i.turn != turn {
                return Err("The connection was cut.".into());
            }
            (i.control, i.spend)
        };
        if !control {
            return Err("Control from the website is switched off at the computer.".into());
        }
        let o = order(c).ok_or("This version of the bot does not know the command.")?;
        say!("[WEBSITE] {}", match &o {
            Order::Do(c) => format!("{c:?}"),
            Order::Hold(m) => format!("Break of {m} minutes"),
            Order::Job { id, on } => format!("Job {} {}", id.chars().filter(|c| c.is_ascii_alphanumeric()).take(30).collect::<String>(), if *on { "on" } else { "off" }),
        });
        self.desk.obey(&o, spend)
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn ask(agent: &ureq::Agent, site: &str, what: &str, key: Option<&Key>, body: &Value) -> Result<(u16, Value), String> {
    let mut r = agent.post(format!("{site}/api/bot/{what}")).header("User-Agent", "ClashRektBot").content_type("application/json");
    if let Some(k) = key {
        r = r.header("Authorization", format!("Bearer {}", k.token));
    }
    web::json(r.send(body.to_string()), 256 * 1024)
}
