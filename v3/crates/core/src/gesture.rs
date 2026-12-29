//! Two-finger gestures: `input` can't do them, so a small helper (u2.jar of uiautomator2) runs on the emulator.
use crate::{device, paths, process, say, Control};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PORT: u16 = 9008;
const JAR: &str = "/data/local/tmp/u2.jar";

#[derive(Default)]
pub struct Helper {
    /// the shell the helper runs in; it ends when this is closed
    run: Option<std::net::TcpStream>,
    /// a stop ends the waiting here as well
    ctl: Option<Arc<Control>>,
    /// it did not start a moment ago: not every zoom waits half a minute for it
    failed: Option<Instant>,
}

const REST: Duration = Duration::from_secs(120);

fn http(serial: &str, method: &str, path: &str, body: Option<&Value>, limit: f64) -> std::io::Result<Vec<u8>> {
    let mut s = device::service(serial, &format!("tcp:{PORT}"), limit)?;
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
               Connection: close\r\n\r\n{body}", body.len())?;
    let (mut d, mut part) = (vec![], [0u8; 4096]);
    loop {
        let n = s.read(&mut part)?;
        d.extend_from_slice(&part[..n]);
        let Some(head) = d.windows(4).position(|w| w == b"\r\n\r\n") else {
            if n == 0 {
                return Err(std::io::Error::other("no answer from the gesture helper"));
            }
            continue;
        };
        let text = String::from_utf8_lossy(&d[..head]).to_lowercase();
        let length = text.lines().find_map(|l| l.strip_prefix("content-length:")?.trim().parse::<usize>().ok());
        let whole = length.is_some_and(|l| d.len() >= head + 4 + l);
        if whole || n == 0 {
            if !text.lines().next().unwrap_or("").contains(" 200") {
                return Err(std::io::Error::other("the gesture helper refused"));
            }
            let end = length.map_or(d.len(), |l| (head + 4 + l).min(d.len()));
            let mut body = d[head + 4..end].to_vec();
            if text.contains("transfer-encoding: chunked") {
                body = unchunk(&body);
            }
            return Ok(body);
        }
    }
}

fn unchunk(mut d: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    while let Some(i) = d.windows(2).position(|w| w == b"\r\n") {
        let n = usize::from_str_radix(String::from_utf8_lossy(&d[..i]).trim(), 16).unwrap_or(0);
        if n == 0 || d.len() < i + 2 + n {
            break;
        }
        out.extend_from_slice(&d[i + 2..i + 2 + n]);
        d = d.get(i + 4 + n..).unwrap_or(&[]);
    }
    out
}

/// The game's own view, or the whole window: `mask` says which fields of the selector count.
fn view(id: &str) -> Value {
    json!({"mask": 0x200000, "childOrSibling": [], "childOrSiblingSelector": [], "resourceId": id})
}

impl Helper {
    pub fn new(ctl: Arc<Control>) -> Helper {
        Helper { ctl: Some(ctl), ..Default::default() }
    }

    fn stopped(&self) -> bool {
        self.ctl.as_ref().is_some_and(|c| !c.is_running())
    }

    fn alive(serial: &str) -> bool {
        http(serial, "GET", "/ping", None, 3.0).is_ok_and(|d| d == b"pong")
    }

    fn start(&mut self, serial: &str) -> bool {
        if Self::alive(serial) {
            return true;
        }
        self.run = None;
        if self.stopped() || self.failed.is_some_and(|t| t.elapsed() < REST) {
            return false;
        }
        let local = paths::app("Tools/uiautomator2_data/assets/u2.jar");
        let Ok(jar) = std::fs::read(&local) else {
            say!("[ZOOM] {} is missing, the bot can't zoom", local.display());
            return false;
        };
        let sum = format!("{:x}", md5::compute(&jar));
        let shell = |c: &str| {
            let mut d = vec![];
            let _ = device::service(serial, &format!("shell:{c}"), 10.0).and_then(|mut s| s.read_to_end(&mut d));
            String::from_utf8_lossy(&d).into_owned()
        };
        if !shell(&format!("toybox md5sum {JAR}")).contains(&sum) {
            let Some(adb) = device::adb_program() else { return false };
            let mut c = process::hidden(adb);
            c.args(["-s", serial, "push"]).arg(&local).arg(JAR);
            if !process::output(c, None, 30.0).is_some_and(|(ok, _)| ok) {
                say!("[ZOOM] The gesture helper could not be copied to the emulator");
                return false;
            }
        }
        self.run = device::service(serial, &format!("shell:CLASSPATH={JAR} app_process / com.wetest.uia2.Main"), 1.0).ok();
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            if Self::alive(serial) {
                self.failed = None;
                return true;
            }
            if self.stopped() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        say!("[ZOOM] The gesture helper did not start on the emulator, next try in 2 minutes");
        self.failed = Some(Instant::now());
        false
    }

    fn call(&mut self, serial: &str, method: &str, params: Value) -> Option<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        for attempt in 0..2 {
            if !self.start(serial) {
                return None;
            }
            match http(serial, "POST", "/jsonrpc/0", Some(&body), 15.0) {
                Ok(d) => {
                    let v: Value = serde_json::from_slice(&d).ok()?;
                    if v["error"].is_null() {
                        return Some(v["result"].clone());
                    }
                    let why = v["error"].to_string();
                    if !(why.contains("not connected") || why.contains("DeadObject") || why.contains("DeadSystem")) {
                        return None;
                    }
                }
                Err(e) if attempt == 1 => say!("[ZOOM] The gesture helper does not answer: {e}"),
                Err(_) => {}
            }
            self.run = None;
            std::thread::sleep(Duration::from_millis(500));
        }
        None
    }

    fn retry(&mut self, serial: &str, method: &str, params: Value) -> bool {
        let mut delay = 350.0;
        for _ in 0..5 {
            if self.call(serial, method, params.clone()).is_some_and(|v| v != Value::Bool(false)) {
                return true;
            }
            if self.stopped() || self.failed.is_some_and(|t| t.elapsed() < REST) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(delay as u64));
            delay *= 1.4;
        }
        false
    }

    pub fn pinch(&mut self, serial: &str, from: [(i32, i32); 2], to: [(i32, i32); 2], steps: i32) -> bool {
        if !self.start(serial) {
            return false;
        }
        let mut game = None;
        for (id, wait) in [("com.supercell.clashofclans:id/stage", 5000), ("android:id/content", 1000)] {
            if self.call(serial, "waitForExists", json!([view(id), wait])) == Some(Value::Bool(true)) {
                game = Some(view(id));
                break;
            }
        }
        let Some(game) = game else {
            say!("[ZOOM] The game's window was not found");
            return false;
        };
        let p = |a: (i32, i32)| json!({"x": a.0, "y": a.1});
        self.retry(serial, "gesture", json!([game, p(from[0]), p(from[1]), p(to[0]), p(to[1]), steps]))
    }

    pub fn drag(&mut self, serial: &str, a: (i32, i32), b: (i32, i32), seconds: f64) -> bool {
        self.retry(serial, "drag", json!([a.0, a.1, b.0, b.1, (seconds * 200.0) as i32]))
    }
}
