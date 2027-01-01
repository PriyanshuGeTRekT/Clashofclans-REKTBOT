//! The emulator. `Adb` talks to the adb server over its socket, so no program is started for a tap or a picture.
use crate::{paths, process, say, Control, Halt, Res};
use imgproc::Img;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the bot needs from a device. Tests use a made-up game with a made-up clock.
pub trait Device: Send + Sync {
    fn screenshot(&self) -> Res<Img>;
    /// `input tap 10 20`, `input swipe ...`: one or more commands, separated by " ; "
    fn input(&self, commands: &str) -> Res<()>;
    fn shell(&self, command: &str) -> String;
    /// Two fingers at once, from a and b to c and d.
    fn pinch(&self, from: [(i32, i32); 2], to: [(i32, i32); 2], steps: i32) -> bool;
    fn drag(&self, from: (i32, i32), to: (i32, i32), seconds: f64) -> bool;
    /// A picture taken as a video: it shows the Supercell ID window, which screenshots leave out on some emulators.
    fn recorded(&self) -> Option<Img> {
        None
    }
    /// Seconds since 1970.
    fn now(&self) -> f64 {
        chrono::Local::now().timestamp_millis() as f64 / 1000.0
    }
    fn wait(&self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
    }
}

pub const RECONNECT_SECONDS: f64 = 150.0;

pub struct Adb {
    ctl: Arc<Control>,
    target: Mutex<Target>,
    pub(crate) helper: Mutex<crate::gesture::Helper>,
    /// the last screenshot as it came, for its memory
    raw: Mutex<Vec<u8>>,
    /// tells whether the window of the emulator is closed, so that nobody waits for it
    pub gone: std::sync::RwLock<Option<Box<dyn Fn() -> bool + Send + Sync>>>,
}

#[derive(Clone, Default)]
struct Target {
    host: String,
    port: String,
    /// the name adb gives the device, once it was found
    serial: Option<String>,
}

pub fn adb_program() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    let mut places = vec![paths::app("Tools/adb").join(exe), paths::app("Tools/platform-tools").join(exe)];
    places.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths).map(|p| p.join(exe)));
    places.into_iter().find(|p| p.is_file())
}

fn server_port() -> u16 {
    std::env::var("ANDROID_ADB_SERVER_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(5037)
}

/// Start the adb server when it is not running.
pub fn start_server() -> bool {
    if TcpStream::connect_timeout(&([127, 0, 0, 1], server_port()).into(), Duration::from_millis(500)).is_ok() {
        return true;
    }
    let Some(exe) = adb_program() else {
        say!("[ADB] adb was not found in Tools/adb or on this computer");
        return false;
    };
    let mut c = process::hidden(exe);
    c.arg("start-server");
    process::output(c, None, 30.0).is_some_and(|(ok, _)| ok)
}

fn send(s: &mut TcpStream, text: &str) -> std::io::Result<()> {
    s.write_all(format!("{:04x}{text}", text.len()).as_bytes())?;
    let mut answer = [0; 4];
    s.read_exact(&mut answer)?;
    if &answer == b"OKAY" {
        return Ok(());
    }
    Err(std::io::Error::other(block(s).unwrap_or_else(|_| "refused by adb".into())))
}

fn block(s: &mut TcpStream) -> std::io::Result<String> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let n = usize::from_str_radix(&String::from_utf8_lossy(&n), 16).map_err(std::io::Error::other)?;
    let mut d = vec![0; n];
    s.read_exact(&mut d)?;
    Ok(String::from_utf8_lossy(&d).into_owned())
}

fn open(limit: f64) -> std::io::Result<TcpStream> {
    let to = ([127, 0, 0, 1], server_port()).into();
    let s = TcpStream::connect_timeout(&to, Duration::from_secs(2)).or_else(|e| {
        if start_server() { TcpStream::connect_timeout(&to, Duration::from_secs(2)) } else { Err(e) }
    })?;
    s.set_read_timeout(Some(Duration::from_secs_f64(limit)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    s.set_nodelay(true)?;
    Ok(s)
}

/// A question to the adb server itself, for example "devices" or "connect:127.0.0.1:5555".
pub fn host(question: &str, limit: f64) -> std::io::Result<String> {
    let mut s = open(limit)?;
    send(&mut s, &format!("host:{question}"))?;
    block(&mut s)
}

/// (serial, state) of every device adb knows.
pub fn devices() -> Vec<(String, String)> {
    host("devices", 10.0).unwrap_or_default().lines()
        .filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.trim().into(), b.trim().to_lowercase())).collect()
}

/// A connection to a service on the device: "shell:...", "exec:...", "tcp:9008".
pub fn service(serial: &str, name: &str, limit: f64) -> std::io::Result<TcpStream> {
    let mut s = open(limit)?;
    send(&mut s, &format!("host:transport:{serial}"))?;
    send(&mut s, name)?;
    Ok(s)
}

fn everything(serial: &str, name: &str, limit: f64) -> std::io::Result<Vec<u8>> {
    let mut d = vec![];
    service(serial, name, limit)?.read_to_end(&mut d)?;
    Ok(d)
}

/// The same into memory that is there already: a screenshot has 6 MB, and there is one every second.
fn all_into(d: &mut Vec<u8>, serial: &str, name: &str, limit: f64) -> std::io::Result<()> {
    d.clear();
    service(serial, name, limit)?.read_to_end(d).map(|_| ())
}

/// Picture from `screencap` without -p: width, height, format, sometimes the colour space, then RGBA.
fn raw_picture(d: &[u8]) -> Option<Img> {
    let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
    let (w, h, format) = (n(0)?, n(4)?, n(8)?);
    if !(1..=10000).contains(&w) || !(1..=10000).contains(&h) || !matches!(format, 1 | 2) {
        return None;
    }
    let start = d.len().checked_sub(w * h * 4).filter(|s| matches!(s, 12 | 16))?;
    let mut out = vec![0; w * h * 3];
    for (to, p) in out.chunks_exact_mut(3).zip(d[start..].chunks_exact(4)) {
        to.copy_from_slice(&[p[2], p[1], p[0]]);
    }
    Some(Img { w, h, c: 3, d: out })
}

fn port_fits(serial: &str, port: &str) -> bool {
    if let Some((_, p)) = serial.rsplit_once(':') {
        return p == port;
    }
    serial.strip_prefix("emulator-").and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (n + 1).to_string() == port)
}

impl Adb {
    pub fn new(ctl: Arc<Control>, host: &str, port: &str) -> Adb {
        let host = if host.trim().is_empty() { "127.0.0.1" } else { host.trim() };
        let helper = Mutex::new(crate::gesture::Helper::new(ctl.clone()));
        Adb { ctl, target: Mutex::new(Target { host: host.into(), port: port.trim().into(), serial: None }), helper, gone: Default::default(), raw: Default::default() }
    }

    pub fn set_port(&self, port: &str) {
        let mut t = self.target.lock().unwrap();
        t.port = port.into();
        t.serial = None;
    }

    pub fn address(&self) -> String {
        let t = self.target.lock().unwrap();
        format!("{}:{}", t.host, t.port)
    }

    pub fn port(&self) -> String {
        self.target.lock().unwrap().port.clone()
    }

    /// The device as adb calls it, else the address it should have.
    pub fn serial(&self) -> String {
        if let Some(s) = self.target.lock().unwrap().serial.clone() {
            return s;
        }
        let found = self.ready(&devices());
        self.target.lock().unwrap().serial = found.clone();
        found.unwrap_or_else(|| self.address())
    }

    pub fn forget(&self) {
        self.target.lock().unwrap().serial = None;
    }

    pub fn ready(&self, all: &[(String, String)]) -> Option<String> {
        let (address, port) = (self.address(), self.port());
        let up: Vec<&String> = all.iter().filter(|(_, s)| s == "device").map(|(n, _)| n).collect();
        up.iter().find(|n| ***n == address).or_else(|| up.iter().find(|n| port_fits(n, &port))).map(|n| n.to_string())
    }

    /// Make sure adb reaches the emulator; reconnect when it dropped out.
    pub fn ensure_connected(&self) -> Res<()> {
        let address = self.address();
        let mut seen = vec![];
        for _ in 0..3 {
            seen = devices();
            if let Some(s) = self.ready(&seen) {
                self.target.lock().unwrap().serial = Some(s);
                return Ok(());
            }
            if seen.iter().any(|(n, s)| *n == address && s == "unauthorized") {
                return Err(Halt::Failed(format!("adb is not allowed on {address}: accept the USB debugging question in the emulator")));
            }
            let _ = host(&format!("connect:{address}"), 10.0);
            self.pause(1.0)?;
        }
        let state = seen.iter().find(|(n, _)| *n == address).map(|(_, s)| s.as_str()).unwrap_or("missing").to_string();
        if self.reconnect(&state)? {
            return Ok(());
        }
        Err(Halt::DeviceLost(format!("{address} did not come back within {RECONNECT_SECONDS} s (last state: {state})")))
    }

    fn pause(&self, seconds: f64) -> Res<()> {
        let end = std::time::Instant::now() + Duration::from_secs_f64(seconds);
        while std::time::Instant::now() < end {
            self.ctl.check()?;
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn reconnect(&self, state: &str) -> Res<bool> {
        let address = self.address();
        say!("[ADB] Lost the connection to {address} ({state}), reconnecting");
        self.forget();
        let start = std::time::Instant::now();
        let mut restarted = false;
        while start.elapsed().as_secs_f64() < RECONNECT_SECONDS {
            self.ctl.check()?;
            let _ = host(&format!("disconnect:{address}"), 10.0);
            let _ = host(&format!("connect:{address}"), 10.0);
            self.pause(2.0)?;
            if let Some(s) = self.ready(&devices()) {
                say!("[ADB] Reconnected to {s} after {} s", start.elapsed().as_secs());
                self.target.lock().unwrap().serial = Some(s);
                return Ok(true);
            }
            if !restarted && start.elapsed().as_secs() > 30 {
                say!("[ADB] Still not ready, restarting the adb server");
                let _ = open(5.0).and_then(|mut s| send(&mut s, "host:kill"));
                self.pause(1.0)?;
                start_server();
                restarted = true;
            }
            // its window was closed: waiting for it is no use
            if start.elapsed().as_secs() > 10 && self.gone.read().unwrap().as_ref().is_some_and(|gone| gone()) {
                say!("[ADB] The emulator is not open any more");
                return Ok(false);
            }
            self.pause(3.0)?;
        }
        Ok(false)
    }

    fn capture(&self) -> Option<Img> {
        let serial = self.serial();
        // raw is several times faster than letting the emulator make a PNG of it first
        {
            let mut d = self.raw.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(img) = all_into(&mut d, &serial, "exec:screencap", 15.0).ok().and_then(|_| raw_picture(&d)) {
                return Some(img);
            }
        }
        everything(&serial, "exec:screencap -p", 15.0).ok().and_then(|d| Img::decode(&d))
    }
}

impl Device for Adb {
    fn screenshot(&self) -> Res<Img> {
        self.ctl.check()?;
        self.ensure_connected()?;
        for attempt in 0..3 {
            if let Some(img) = self.capture() {
                return Ok(img);
            }
            self.ctl.check()?;
            say!("[ADB] No usable screenshot, trying again");
            if attempt == 1 && !self.reconnect("no screenshot")? {
                break;
            }
            self.pause(0.5)?;
        }
        Err(Halt::DeviceLost(format!("{} is connected but gives no screenshots (emulator frozen?)", self.address())))
    }

    fn input(&self, commands: &str) -> Res<()> {
        self.ctl.check()?;
        // a failed tap is not fatal: the next screenshot looks after the connection
        if let Err(e) = everything(&self.serial(), &format!("shell:{commands}"), 30.0) {
            say!("[ADB] {} failed: {e}", commands.split(' ').take(2).collect::<Vec<_>>().join(" "));
            self.forget();
        }
        Ok(())
    }

    fn shell(&self, command: &str) -> String {
        match everything(&self.serial(), &format!("shell:{command}"), 20.0) {
            Ok(d) => String::from_utf8_lossy(&d).trim().to_string(),
            Err(e) => {
                say!("[ADB] {} failed: {e}", command.split(' ').next().unwrap_or(""));
                String::new()
            }
        }
    }

    fn pinch(&self, from: [(i32, i32); 2], to: [(i32, i32); 2], steps: i32) -> bool {
        self.helper.lock().unwrap_or_else(|e| e.into_inner()).pinch(&self.serial(), from, to, steps)
    }

    fn drag(&self, from: (i32, i32), to: (i32, i32), seconds: f64) -> bool {
        self.helper.lock().unwrap_or_else(|e| e.into_inner()).drag(&self.serial(), from, to, seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_pictures_with_both_headers() {
        let pixels = [10u8, 20, 30, 255, 40, 50, 60, 255];
        for extra in [&[][..], &[0u8, 0, 0, 0][..]] {
            let mut d: Vec<u8> = [2u32, 1, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
            d.extend_from_slice(extra);
            d.extend_from_slice(&pixels);
            assert_eq!(raw_picture(&d).unwrap().d, [30, 20, 10, 60, 50, 40]);
        }
        assert!(raw_picture(b"\x89PNG and more").is_none());
        assert!(raw_picture(&[]).is_none());
    }

    #[test]
    fn serials_and_ports() {
        assert!(port_fits("127.0.0.1:21503", "21503"));
        assert!(port_fits("emulator-5554", "5555"));
        assert!(!port_fits("emulator-5554", "5554"));
        assert!(!port_fits("R58M123", "5555"));
    }
}
