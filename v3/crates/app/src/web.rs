//! The same page for a browser: on this computer, or with a password on the home network (phone, computer without a screen).
//!
//! Every website open in a browser can send requests to this computer. So nothing but the first page is answered without a
//! session, requests from other sites are refused, and without a password only this computer's own name is accepted (a
//! website can point its own name here). The password is sent once and never kept in an address.
use crate::{api, app::App, files};
use core3::{say, Config};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MOST_BODY: usize = 1 << 20;
const MOST_CONNECTIONS: usize = 40;

struct Rules {
    password: String,
    /// proves that the password was given; new with every start
    session: String,
    wrong: Mutex<()>,
}

pub struct Server {
    port: u16,
    lan: bool,
    password: String,
    over: Arc<std::sync::atomic::AtomicBool>,
}

impl Server {
    fn stop(&self) {
        self.over.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port)); // wakes the thread that waits for the next visitor
    }
}

/// Start, move or stop the page so that it fits the settings.
pub fn apply(app: &Arc<App>, c: &Config, always: bool, now: &mut Option<Server>) {
    let port = std::env::var("CRB_WEB_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(c.int("SMART_WEB_PORT").clamp(1024, 65535) as u16);
    let password = c.text("SMART_WEB_PASSWORD").trim().to_string();
    let lan = c.on("SMART_WEB_LAN") && !password.is_empty();
    let wanted = always || c.on("SMART_WEB_ENABLED");
    if wanted && now.as_ref().is_some_and(|s| (s.port, s.lan, &s.password) == (port, lan, &password)) {
        return;
    }
    let moved = now.is_some();
    if let Some(s) = now.take() {
        s.stop();
        say!("[WEB] The page is switched off");
    }
    *app.web_address.lock().unwrap() = None;
    if !wanted {
        return app.changed();
    }
    if c.on("SMART_WEB_LAN") && password.is_empty() {
        say!("[WEB] The page stays on this computer until it has a password");
    }
    let mut opened = open(app, port, lan, &password);
    // the page before may need a moment to let go of the port
    for _ in 0..if moved { 20 } else { 0 } {
        if opened.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        opened = open(app, port, lan, &password);
    }
    match opened {
        Ok(s) => {
            let address = lan.then(own_address).flatten().map_or("127.0.0.1".into(), |a| a.to_string());
            say!("[WEB] The page is at http://{address}:{port}/");
            *app.web_address.lock().unwrap() = Some(format!("http://{address}:{port}/"));
            *now = Some(s);
        }
        Err(e) => say!("[WEB] The page could not be opened on port {port}: {e}"),
    }
    app.changed();
}

/// The address of this computer in the home network. Nothing is sent.
fn own_address() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.1.1:9").ok()?;
    Some(s.local_addr().ok()?.ip()).filter(|a| !a.is_loopback() && !a.is_unspecified())
}

pub fn secret() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn open(app: &Arc<App>, port: u16, lan: bool, password: &str) -> std::io::Result<Server> {
    let socket = TcpListener::bind((if lan { "0.0.0.0" } else { "127.0.0.1" }, port))?;
    let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rules = Arc::new(Rules { password: password.into(), session: secret(), wrong: Mutex::new(()) });
    let (app, end) = (app.clone(), over.clone());
    std::thread::Builder::new().name("web page".into()).spawn(move || {
        let busy = Arc::new(AtomicUsize::new(0));
        for visitor in socket.incoming() {
            if end.load(SeqCst) {
                return;
            }
            let Ok(s) = visitor else { continue };
            if busy.load(SeqCst) >= MOST_CONNECTIONS {
                continue;
            }
            busy.fetch_add(1, SeqCst);
            let (app, rules, end, count) = (app.clone(), rules.clone(), end.clone(), busy.clone());
            let started = std::thread::Builder::new().spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&app, &rules, &end, s)));
                count.fetch_sub(1, SeqCst);
            });
            if started.is_err() {
                busy.fetch_sub(1, SeqCst);
            }
        }
    })?;
    Ok(Server { port, lan, password: password.into(), over })
}

#[derive(Default, Debug)]
struct Request {
    method: String,
    path: String,
    query: String,
    host: String,
    origin: Option<String>,
    site: Option<String>,
    session: Option<String>,
    body: Vec<u8>,
}

fn read(s: &TcpStream) -> Option<Request> {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(20))).ok()?;
    let mut r = BufReader::new(s.take(16 * 1024));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut first = line.split_whitespace();
    let mut q = Request { method: first.next()?.into(), ..Default::default() };
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    (q.path, q.query) = (path.into(), query.into());
    let mut length = 0usize;
    loop {
        line.clear();
        if r.read_line(&mut line).ok()? == 0 {
            return None; // cut off, or more than an honest browser sends
        }
        let h = line.trim_end();
        if h.is_empty() {
            break;
        }
        let (name, value) = h.split_once(':')?;
        let value = value.trim().to_string();
        match name.to_ascii_lowercase().as_str() {
            "host" => q.host = value.to_lowercase(),
            "origin" => q.origin = Some(value.to_lowercase()),
            "sec-fetch-site" => q.site = Some(value.to_lowercase()),
            "content-length" => length = value.parse().ok().filter(|n| *n <= MOST_BODY)?,
            "transfer-encoding" => return None,
            "cookie" => q.session = value.split(';').find_map(|c| c.trim().strip_prefix("crb=").map(String::from)),
            _ => {}
        }
    }
    r.get_mut().set_limit(length as u64);
    let mut body = vec![0; length];
    r.read_exact(&mut body).ok()?;
    q.body = body;
    Some(q)
}

fn send(mut s: &TcpStream, code: u16, kind: &str, body: &[u8], more: &str) {
    let word = match code { 200 => "OK", 303 => "See Other", 403 => "Forbidden", 404 => "Not Found", _ => "Error" };
    let head = format!("HTTP/1.1 {code} {word}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{SAFETY}{more}\r\n", body.len());
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush());
}

/// Not inside another page, no guessing of file kinds, nothing loaded from elsewhere.
const SAFETY: &str = "X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
    Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
    font-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\n";
const NEVER_KEEP: &str = "Cache-Control: no-store\r\n";

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn own_name(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') { rest.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

/// Did a page of another website send this? Browsers say so.
fn foreign(q: &Request) -> bool {
    q.site.as_deref().is_some_and(|s| s != "same-origin" && s != "none")
        || q.origin.as_deref().is_some_and(|o| o.split_once("://").map(|x| x.1) != Some(q.host.as_str()))
}

fn answer(app: &Arc<App>, rules: &Rules, over: &std::sync::atomic::AtomicBool, s: TcpStream) {
    let Some(q) = read(&s) else { return };
    let text = |code, t: &str| send(&s, code, "text/plain; charset=utf-8", t.as_bytes(), NEVER_KEEP);
    if rules.password.is_empty() && !own_name(&q.host) {
        return text(403, "Without a password this page only works at http://127.0.0.1. Set a password to use another name.");
    }
    if q.method == "POST" && foreign(&q) || q.path != "/" && foreign(&q) {
        return text(403, "Another website sent this request, so it was refused.");
    }
    if !rules.password.is_empty() && !q.session.as_deref().is_some_and(|c| same(c, &rules.session)) {
        return log_in(rules, &q, &s);
    }
    match (q.method.as_str(), q.path.as_str()) {
        ("GET", "/events") => events(app, over, &s),
        ("GET", "/live.jpg") => match app.live_picture() {
            Some(p) => send(&s, 200, "image/jpeg", &p, NEVER_KEEP),
            None => text(404, "No picture"),
        },
        ("GET", path) => match files::get(path) {
            Some(f) => send(&s, 200, f.kind, &f.data, if f.keep { "Cache-Control: private, max-age=86400\r\n" } else { NEVER_KEEP }),
            None => text(404, "Not found"),
        },
        ("POST", path) => {
            let Some(what) = path.strip_prefix("/api/") else { return text(404, "Not found") };
            let body: Value = if q.body.is_empty() { json!({}) } else {
                match serde_json::from_slice(&q.body) {
                    Ok(v) => v,
                    Err(_) => return text(400, "Not understood"),
                }
            };
            match api::ask(app, what, &body, api::From::Web) {
                Ok(v) => send(&s, 200, "application/json", v.to_string().as_bytes(), NEVER_KEEP),
                Err(e) => text(409, &e),
            }
        }
        _ => text(404, "Not found"),
    }
}

fn log_in(rules: &Rules, q: &Request, s: &TcpStream) {
    let given = match (q.method.as_str(), q.path.as_str()) {
        ("POST", "/login") => String::from_utf8_lossy(&q.body).split('&').find_map(|p| p.strip_prefix("password=").map(plain)),
        ("GET", "/") => q.query.split('&').find_map(|p| p.strip_prefix("t=").map(plain)), // a bookmark of version 2
        _ => return send(s, 403, "text/plain; charset=utf-8", b"Password needed", NEVER_KEEP),
    };
    let mut wrong = "";
    if let Some(p) = given {
        // one try at a time, and a wrong one takes a while
        let _one = rules.wrong.lock().unwrap_or_else(|e| e.into_inner());
        if same(&p, &rules.password) {
            let cookie = format!("{NEVER_KEEP}Location: /\r\nSet-Cookie: crb={}; HttpOnly; SameSite=Strict; Path=/\r\n", rules.session);
            return send(s, 303, "text/plain", b"", &cookie);
        }
        std::thread::sleep(Duration::from_millis(1000));
        wrong = "<p role=alert>That is not the password.</p>";
    }
    let page = format!("<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
        <title>Clash Rekt Bot</title><style>body{{font:17px/1.5 system-ui,sans-serif;background:#eaede8;color:#1b1f1a;\
        display:grid;place-content:center;min-height:90vh}}form{{display:grid;gap:14px;width:min(20rem,84vw)}}input,button{{font:inherit;padding:12px 14px;\
        border-radius:10px;border:1px solid #899085;background:#fff;color:inherit}}button{{background:#d11f45;border:0;color:#fff;font-weight:700}}\
        </style><form method=post action=/login><h1>Clash Rekt Bot</h1><label for=p>Password from the settings of the bot</label>\
        <input id=p name=password type=password autocomplete=current-password autofocus required>{wrong}<button>Open</button></form></html>");
    send(s, 200, "text/html; charset=utf-8", page.as_bytes(), NEVER_KEEP);
}

/// A form value: + and %41
fn plain(v: &str) -> String {
    let (mut out, b) = (vec![], v.as_bytes());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Everything that changes, for as long as the page is open.
fn events(app: &Arc<App>, over: &std::sync::atomic::AtomicBool, mut s: &TcpStream) {
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n{SAFETY}{NEVER_KEEP}\r\n");
    if s.write_all(head.as_bytes()).is_err() {
        return;
    }
    let (tx, rx) = sync_channel::<String>(500);
    let id = app.listen(move |m| {
        let _ = tx.try_send(m.to_string());
    });
    let mut alive = s.write_all(format!("data: {}\n\n", json!(["you", id])).as_bytes()).is_ok();
    while alive && !over.load(SeqCst) && !app.quitting.load(SeqCst) {
        alive = match rx.recv_timeout(Duration::from_secs(25)) {
            Ok(m) => s.write_all(format!("data: {m}\n\n").as_bytes()).is_ok(),
            Err(RecvTimeoutError::Timeout) => s.write_all(b": still here\n\n").is_ok(),
            Err(RecvTimeoutError::Disconnected) => false,
        };
    }
    app.forget(id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_request_is_it() {
        let q = |host: &str, origin: Option<&str>, site: Option<&str>| Request {
            host: host.into(), origin: origin.map(String::from), site: site.map(String::from), ..Default::default() };
        assert!(!foreign(&q("127.0.0.1:8765", Some("http://127.0.0.1:8765"), Some("same-origin"))));
        assert!(!foreign(&q("127.0.0.1:8765", None, None)));
        assert!(foreign(&q("127.0.0.1:8765", Some("https://evil.example"), None)));
        assert!(foreign(&q("127.0.0.1:8765", Some("null"), None)));
        assert!(foreign(&q("127.0.0.1:8765", None, Some("cross-site"))));
        assert!(foreign(&q("127.0.0.1:8765", None, Some("same-site"))));
        assert!(own_name("localhost:8765") && own_name("[::1]:8765") && own_name("127.0.0.1"));
        assert!(!own_name("evil.example:8765") && !own_name("127.0.0.1.evil.example") && !own_name(""));
        assert_eq!(plain("a%2Bb+c%zz"), "a+b c%zz");
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
    }
}
