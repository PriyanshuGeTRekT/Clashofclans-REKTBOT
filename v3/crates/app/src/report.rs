//! "Report a problem": what the person writes, with the log and pictures if wanted, to the team of the project.
//!
//! Nothing is sent before the person presses Send. Names, addresses and keys are taken out of the log first, and it can
//! be read before. Pictures are made small, and only those that are ticked go along.
use crate::app::{lock, App};
use base64::{engine::general_purpose::STANDARD, Engine};
use core3::{config, log, paths, Img};
use imgproc::{resize, Interp};
use regex_lite::Regex;
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

const MOST_LOG: usize = 380 * 1024;
const MOST_PICTURES: usize = 4;
/// of one picture that is sent, in bytes
const MOST_PICTURE: usize = 220 * 1024;
const SAVED: usize = 6;

pub struct Shot {
    id: String,
    /// empty for the picture of the game now and for pictures the person added
    name: String,
    jpeg: Vec<u8>,
}

/// A picture as small as it gets while writing in it can still be read.
fn small(img: &Img) -> Vec<u8> {
    let fit = |most: usize| {
        let by = (most as f64 / img.w.max(img.h) as f64).min(1.0);
        if by < 1.0 { resize(img, ((img.w as f64 * by) as usize).max(1), ((img.h as f64 * by) as usize).max(1), Interp::Area) } else { img.clone() }
    };
    let mut last = vec![];
    for (most, quality) in [(1280, 62), (1280, 45), (1000, 45), (800, 40), (600, 30)] {
        last = fit(most).jpeg(quality);
        if last.len() <= MOST_PICTURE {
            break;
        }
    }
    last
}

/// Takes out what nobody but the owner should read: `names` and what stands for them, keys, mail addresses, player tags and folders with the name of the person.
fn clean(text: &str, names: &[(String, String)]) -> String {
    static RULES: OnceLock<Vec<(Regex, &str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| [
        (r"https?://\S*webhooks?/\S+", "[webhook]"),
        (r"\b\d{6,}:[A-Za-z0-9_-]{30,}", "[key]"),
        (r"\bcrb_[A-Za-z0-9_-]{20,}", "[key]"),
        (r"[\w.+-]+@[\w-]+\.[\w.-]*\w", "[mail]"),
        (r"#[0289PYLQGRJCUV]{6,12}\b", "#[tag]"),
        (r"(?i)([A-Z]:[\\/]+Users[\\/]+|/Users/|/home/)[^\\/\r\n]+", "$1[name]"),
    ].into_iter().map(|(r, to)| (Regex::new(r).expect("a fixed pattern"), to)).collect());
    let mut text = text.to_string();
    for (name, to) in names.iter().filter(|n| n.0.chars().count() >= 3) {
        text = text.replace(name.as_str(), to);
    }
    for (rule, to) in rules {
        text = rule.replace_all(&text, *to).into_owned();
    }
    text
}

/// The secrets of the settings and the names of the accounts.
fn names() -> Vec<(String, String)> {
    let c = config::load(None);
    let secrets = config::catalogue()["settings"].as_array().into_iter().flatten().filter_map(|s| s["key"].as_str()).filter(|k| crate::api::secret(k))
        .filter_map(|k| c.get(k).as_str().filter(|v| v.len() >= 4).map(|v| (v.to_string(), "[key]".to_string()))).collect::<Vec<_>>();
    let mut accounts: Vec<(String, String)> = host::accounts::all().into_iter().enumerate().map(|(i, a)| (a.0, format!("[account {}]", i + 1))).collect();
    accounts.sort_by_key(|a| std::cmp::Reverse(a.0.len())); // "Max" stands in "Max two"
    secrets.into_iter().chain(accounts).collect()
}

fn os() -> &'static str {
    if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" }
}

fn emulator() -> String {
    let now = config::load(None).get("EMULATOR_SELECTION");
    let s = config::setting("EMULATOR_SELECTION");
    s.and_then(|s| s["choices"].as_array()).and_then(|all| all.iter().find(|c| c[0] == now)).and_then(|c| c[1].as_str()).or(now.as_str()).unwrap_or_default().into()
}

/// Numbers and switches that are not as they were delivered. Words are left out: they can hold names.
fn changed() -> String {
    let c = config::load(None);
    config::catalogue()["settings"].as_array().into_iter().flatten().filter_map(|s| {
        let (key, now) = (s["key"].as_str()?, c.get(s["key"].as_str()?));
        (matches!(s["kind"].as_str(), Some("bool" | "int" | "float" | "choice")) && !crate::api::secret(key) && now != s["default"]).then(|| format!("{key}={now}"))
    }).collect::<Vec<_>>().join(", ")
}

/// The end of a text, from the beginning of a line.
fn tail(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut at = text.len() - most;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    text[at..].split_once('\n').map_or("", |t| t.1)
}

/// What goes along as the log: this run of the program, and before it the sessions of the last days while there is room.
fn text() -> String {
    let now = log::recent(5000).join("\n");
    let mut parts = vec![format!("---- now ----\n{}", tail(&now, MOST_LOG))];
    let mut left = MOST_LOG.saturating_sub(parts[0].len());
    let mut files: Vec<String> = std::fs::read_dir(paths::data("logs")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("log-20") && n.ends_with(".txt") && log::began().is_none_or(|b| n[..] < b[..])).collect();
    files.sort();
    for f in files.iter().rev().take(3) {
        if left < 4096 {
            break;
        }
        let whole = std::fs::read(paths::data("logs").join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let part = tail(&whole, left - 64);
        left = left.saturating_sub(part.len() + 64);
        parts.push(format!("---- {f} ----\n{part}"));
    }
    parts.reverse();
    let head = format!("Clash Rekt Bot {}, {} {}, {}\nChanged settings: {}", env!("CARGO_PKG_VERSION"), os(), std::env::consts::ARCH, emulator(), changed());
    clean(&format!("{head}\n{}", parts.join("\n")), &names())
}

fn show(s: &Shot, web: bool) -> Value {
    let mut v = json!({ "id": s.id, "name": s.name });
    if web {
        v["pic"] = format!("data:image/jpeg;base64,{}", STANDARD.encode(&s.jpeg)).into();
    }
    v
}

fn new_id() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_string()
}

/// The pictures that can go along: the game now, and the screens the bot saved in the last days because something was wrong.
fn look(app: &App) -> Vec<Shot> {
    let mut all = vec![];
    if let Some(i) = app.picture_now() {
        all.push(Shot { id: new_id(), name: "now".into(), jpeg: small(&i) });
    }
    let week = SystemTime::now() - Duration::from_secs(7 * 86400);
    let mut saved: Vec<(SystemTime, std::path::PathBuf)> = std::fs::read_dir(paths::data("logs")).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "png")).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).filter(|p| p.0 > week).collect();
    saved.sort_by_key(|p| std::cmp::Reverse(p.0));
    for (_, p) in saved.into_iter().take(SAVED) {
        if let Some(i) = Img::load(&p).filter(|i| i.w > 300 && i.h > 200) {
            all.push(Shot { id: new_id(), name: p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), jpeg: small(&i) });
        }
    }
    all
}

/// A picture the person chose, as the bytes of its file.
pub fn add(app: &App, file: &[u8], web: bool) -> Result<Value, String> {
    let i = Img::decode(file).filter(|i| i.w > 1 && i.h > 1).ok_or("This picture cannot be read. Use PNG or JPEG.")?;
    let s = Shot { id: new_id(), name: String::new(), jpeg: small(&i) };
    let v = show(&s, web);
    let mut all = lock(&app.report);
    all.push(s);
    // somebody who adds and adds
    if all.len() > 40 {
        all.remove(0);
    }
    Ok(v)
}

/// For the window.
pub fn picture(app: &App, id: &str) -> Option<Img> {
    Img::decode(&lock(&app.report).iter().find(|s| s.id == id)?.jpeg)
}

pub fn ask(app: &Arc<App>, body: &Value, web: bool) -> Result<Value, String> {
    let said = |k: &str| body[k].as_str().unwrap_or_default().trim().to_string();
    match body["do"].as_str().unwrap_or_default() {
        "look" => {
            let new = look(app);
            let v: Vec<Value> = new.iter().map(|s| show(s, web)).collect();
            *lock(&app.report) = new;
            Ok(json!({ "pictures": v }))
        }
        "add" => add(app, &STANDARD.decode(said("data")).map_err(|_| "This picture cannot be read. Use PNG or JPEG.")?, web),
        "log" => {
            let text = text();
            if web {
                return Ok(json!({ "text": text }));
            }
            let path = paths::data("logs/what-is-sent.txt");
            std::fs::create_dir_all(paths::data("logs")).and_then(|_| std::fs::write(&path, text)).and_then(|_| open::that_detached(path)).map(|_| Value::Null).map_err(|e| e.to_string())
        }
        "send" => {
            let (title, words) = (said("title"), said("text"));
            if title.chars().count() < 4 || words.chars().count() < 10 {
                return Err("Write a title and a sentence or two about what happened.".into());
            }
            let n = app.website().report(&body_of(app, body))?;
            lock(&app.report).clear();
            Ok(json!({ "number": n }))
        }
        _ => Err("The program does not know this request.".into()),
    }
}

/// What is sent: nothing else goes along.
fn body_of(app: &App, body: &Value) -> Value {
    let said = |k: &str| body[k].as_str().unwrap_or_default().trim().to_string();
    let wanted: Vec<&str> = body["pictures"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let pictures: Vec<String> = lock(&app.report).iter().filter(|s| wanted.contains(&s.id.as_str())).take(MOST_PICTURES).map(|s| STANDARD.encode(&s.jpeg)).collect();
    let kind = said("kind");
    json!({
        "kind": if kind.is_empty() { "bug" } else { &kind }, "title": said("title"), "text": said("text"), "contact": said("contact"), "os": os(), "version": env!("CARGO_PKG_VERSION"), "emulator": emulator(),
        "log": (body["log"] == true).then(text), "pictures": pictures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_keys_do_not_leave() {
        let names = [("Max two".to_string(), "[account 2]".to_string()), ("Max".to_string(), "[account 1]".to_string()), ("ab".to_string(), "x".to_string())];
        let log = "10:00:00 [LOG] C:\\Users\\Some One\\AppData\\Local\\x.txt\n/Users/someone/Library/a and /home/someone/b\nProfile Max two, then Max\n\
            player #2PYQ0LGR8 wrote a@example.com\nhttps://discord.com/api/webhooks/123/abcDEF 123456789:AAabcdefghijklmnopqrstuvwxyz012345678 crb_abcdefghijklmnopqrstuvwxyz\ntap 800,450 about";
        let c = clean(log, &names);
        for bad in ["Some One", "someone", "Max", "2PYQ0LGR8", "example.com", "abcDEF", "AAabc", "crb_abc"] {
            assert!(!c.contains(bad), "{bad} in {c}");
        }
        assert!(c.contains("AppData\\Local\\x.txt") && c.contains("[name]/Library/a") && c.contains("tap 800,450 about") && c.contains("[account 2], then [account 1]"), "{c}");
    }

    #[test]
    fn pictures_get_small_and_stay_readable() {
        // the worst picture there is: every dot another colour
        let mut i = Img::new(2560, 1440, 3);
        let mut n = 7u32;
        i.d.iter_mut().for_each(|p| { n = n.wrapping_mul(1664525).wrapping_add(1013904223); *p = (n >> 24) as u8; });
        assert!(small(&i).len() <= MOST_PICTURE * 2);
        let plain = small(&Img::filled(1600, 900, 90));
        let back = Img::decode(&plain).unwrap();
        assert_eq!((back.w, back.h), (1280, 720));
        assert!(plain.len() < 40_000);
    }

    #[test]
    fn the_end_of_a_log_begins_with_a_whole_line() {
        assert_eq!(tail("one\ntwo\nthree", 8), "three");
        assert_eq!(tail("ä\nö\nü", 4), "ü");
        assert_eq!(tail("short", 100), "short");
    }

    /// The whole way: collect, choose, send to a website that only exists here.
    #[test]
    fn a_report_arrives() {
        use std::io::{Read, Write};
        core3::testing::use_repo();
        let app = App::new();
        core3::say!("something happened in /Users/someone/x");
        assert!(ask(&app, &json!({ "do": "look" }), true).unwrap()["pictures"].is_array());
        let png = Img::filled(1600, 900, 70).png();
        let v = ask(&app, &json!({ "do": "add", "data": STANDARD.encode(png) }), true).unwrap();
        assert!(v["pic"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
        assert!(ask(&app, &json!({ "do": "add", "data": STANDARD.encode(b"no picture") }), true).is_err());
        assert!(ask(&app, &json!({ "do": "log" }), true).unwrap()["text"].as_str().unwrap().contains("something happened in /Users/[name]/x"));
        assert!(ask(&app, &json!({ "do": "send", "title": "x", "text": "y" }), true).is_err(), "nothing was written");
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", door.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let (mut s, _) = door.accept().unwrap();
            let (mut all, mut b) = (vec![], [0u8; 65536]);
            loop {
                let n = s.read(&mut b).unwrap();
                all.extend_from_slice(&b[..n]);
                let text = String::from_utf8_lossy(&all).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let long: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|n| n.parse().ok())).unwrap_or(0);
                    if body.len() >= long {
                        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 13\r\nConnection: close\r\n\r\n{\"number\":12}").unwrap();
                        return (head.to_string(), serde_json::from_str::<Value>(body).unwrap());
                    }
                }
            }
        });
        let body = json!({ "kind": "bug", "title": "It stops", "text": "After the first attack it stops.", "contact": "me", "log": true, "pictures": [v["id"]] });
        let n = app.website().report_to(&site, &body_of(&app, &body)).unwrap();
        let (head, sent) = got.join().unwrap();
        assert_eq!(n, 12);
        assert!(head.starts_with("POST /api/bot/report ") && sent["title"] == "It stops" && sent["pictures"].as_array().unwrap().len() == 1 && sent["log"].as_str().unwrap().contains("something happened"), "{head}");
        let back = Img::decode(&STANDARD.decode(sent["pictures"][0].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(back.w, 1280);
    }
}
