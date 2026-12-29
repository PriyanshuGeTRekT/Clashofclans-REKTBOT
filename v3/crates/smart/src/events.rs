//! The session replay: logs/replay/<start>/ with events.jsonl, small pictures and a page that shows the time line. Every
//! event also carries the log lines written since the one before.
use crate::{add_line, commas, stamp};
use core3::{log, paths, say, Bot, Frame};
use imgproc::{resize, Interp};
use serde_json::{json, Value};
use std::path::PathBuf;

const PICTURE: (usize, usize) = (480, 270);
const LOG_LINES: usize = 40;

#[derive(Default)]
struct Replay {
    folder: Option<PathBuf>,
    count: usize,
    /// the page so far, and the totals above it
    rows: String,
    attacks: i64,
    loot: [i64; 3],
    last_line: String,
}

/// Begin a new replay with the next event. Call it when the bot starts.
pub fn start_session(b: &Bot) {
    b.kept::<Replay, _>(|r| *r = Replay::default());
}

/// The log lines after this one.
fn lines_since(last: &str) -> Vec<String> {
    let mut lines = log::recent(400);
    if let Some(i) = lines.iter().rposition(|l| l == last) {
        lines.drain(..=i);
    }
    lines.retain(|l| !l.trim().is_empty());
    lines.drain(..lines.len().saturating_sub(LOG_LINES));
    lines
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

fn number(v: &Value) -> String {
    v.as_i64().map_or("?".into(), commas)
}

fn row(e: &Value) -> String {
    let text = |key: &str| html(e[key].as_str().unwrap_or(""));
    let (title, detail) = if e["kind"] == "attack" && e["stars"].is_number() {
        let army = text("strategy");
        let th = text("th");
        (format!("Attack - {} star(s) with {}", e["stars"], if army.is_empty() { "?" } else { &army }),
            format!("Loot: {} gold, {} elixir, {} dark. Base offered {} / {} / {}{}.", number(&e["gold"]), number(&e["elixir"]), number(&e["dark"]),
                number(&e["offer_gold"]), number(&e["offer_elixir"]), number(&e["offer_dark"]), if th.is_empty() { th } else { format!(", {th}") }))
    } else {
        (crate::capital(&text("kind").replace('_', " ")), text("note"))
    };
    let picture = e["thumb"].as_str().map(|t| format!("<img src=\"{}\" alt=\"\">", html(t))).unwrap_or_default();
    let lines: Vec<&str> = e["log"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    format!("<article><div class=\"t\">{}</div>{picture}<div class=\"b\"><h2>{title}</h2><p>{detail}</p><details><summary>What the bot was \
        doing</summary><pre>{}</pre></details></div></article>\n", text("time"), html(&lines.join("\n")))
}

const STYLE: &str = "body{font:15px/1.5 system-ui,sans-serif;background:#0d1024;color:#e8eaf6;margin:0;padding:24px}
h1{font-size:22px;margin:0 0 4px}.s{color:#9aa0c3;margin-bottom:20px}
article{display:flex;gap:16px;background:#151a36;border:1px solid #262c55;border-radius:12px;padding:14px;margin-bottom:12px}
.t{width:70px;color:#9aa0c3;flex:none}img{width:240px;height:135px;border-radius:8px;flex:none}
.b{min-width:0;flex:1}h2{font-size:16px;margin:0 0 4px}p{margin:0 0 6px;color:#c5c9e8}
pre{white-space:pre-wrap;background:#0d1024;padding:10px;border-radius:8px;font-size:12px;color:#aab}
summary{cursor:pointer;color:#ffb938}";

fn page(name: &str, r: &Replay) -> String {
    let [gold, elixir, dark] = r.loot.map(commas);
    format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>Clash Rekt Bot - session replay</title><style>{STYLE}</style></head><body>
<h1>Session replay - {}</h1><div class=\"s\">{} attack(s) - {gold} gold, {elixir} elixir, {dark} dark</div>\n{}</body></html>", html(name), r.attacks, r.rows)
}

/// Add an event. `data` is an object; `note` in it is the text of the page.
pub(crate) fn record(b: &Bot, kind: &str, data: Value, f: Option<&Frame>) {
    let now = b.now();
    let kind: String = kind.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    b.kept::<Replay, _>(|r| {
        let folder = r.folder.get_or_insert_with(|| paths::data("logs/replay").join(stamp(now, "%Y-%m-%d_%H-%M-%S"))).clone();
        r.count += 1;
        let mut e = json!({"n": r.count, "time": stamp(now, "%H:%M:%S"), "kind": kind});
        for (k, v) in data.as_object().into_iter().flatten() {
            if e.get(k).is_none() {
                e[k.as_str()] = v.clone();
            }
        }
        if let Some(f) = f.filter(|f| !f.is_empty()) {
            let name = format!("{:04}_{kind}.jpg", r.count);
            let small = resize(f, PICTURE.0, PICTURE.1, Interp::Linear).jpeg(80);
            if std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join(&name), small)).is_ok() {
                e["thumb"] = name.into();
            }
        }
        let lines = lines_since(&r.last_line);
        if let Some(l) = lines.last() {
            r.last_line = l.clone();
        }
        e["log"] = lines.into();
        add_line(&folder.join("events.jsonl"), &e);
        r.rows += &row(&e);
        if e["kind"] == "attack" {
            r.attacks += 1;
            for (sum, key) in r.loot.iter_mut().zip(["gold", "elixir", "dark"]) {
                *sum += e[key].as_i64().unwrap_or(0);
            }
        }
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        if let Err(e) = paths::write_whole(&folder.join("index.html"), page(&name, r).as_bytes()) {
            say!("[SMART] The replay page could not be written: {e}");
        }
    });
}

/// The newest replay page, for the button in the window.
pub fn latest() -> Option<PathBuf> {
    std::fs::read_dir(paths::data("logs/replay")).ok()?.flatten().map(|e| e.path().join("index.html")).filter(|p| p.is_file()).max()
}
