//! Android emulators: which are installed, their windows (instances) and ports, starting and restarting the one the
//! bot plays in, and its first setup. A window that belongs to somebody else, a second bot or the user, is never closed.
use crate::{devices, farm, state, sys, sys::Proc};
use core3::{say, Config, Control, Halt, Res};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    BlueStacks,
    LdPlayer,
    Memu,
    Nox,
    Mumu,
    Waydroid,
    Other,
}

use Kind::*;

struct Facts {
    key: &'static str,
    name: &'static str,
    port: u16,
    /// its window program, and what else belongs to it
    windows: &'static [&'static str],
    others: &'static [&'static str],
    listed_as: &'static [&'static str],
    places: &'static [&'static str],
}

impl Kind {
    pub const ALL: [Kind; 7] = [BlueStacks, LdPlayer, Memu, Nox, Mumu, Waydroid, Other];

    fn facts(self) -> Facts {
        match self {
            BlueStacks => Facts {
                key: "bluestacks", name: "BlueStacks", port: 5556, windows: &["HD-Player.exe", "BlueStacks.exe", "BlueStacks"],
                others: &["BlueStacksServices.exe"], listed_as: &["BlueStacks"],
                places: &[r"C:\Program Files\BlueStacks_nxt\HD-Player.exe", r"C:\Program Files (x86)\BlueStacks_nxt\HD-Player.exe", "/Applications/BlueStacks.app"],
            },
            LdPlayer => Facts {
                key: "ldplayer", name: "LDPlayer", port: 5555, windows: &["dnplayer.exe"],
                others: &["LdVBoxHeadless.exe", "Ld9BoxHeadless.exe"], listed_as: &["LDPlayer"],
                places: &[r"C:\LDPlayer\LDPlayer9\dnplayer.exe", r"C:\LDPlayer\LDPlayer4.0\dnplayer.exe", r"C:\LDPlayer\dnplayer.exe"],
            },
            Memu => Facts {
                key: "memu", name: "MEmu", port: 21503, windows: &["MEmu.exe"], others: &["MEmuHeadless.exe"], listed_as: &["MEmu"],
                places: &[r"C:\Program Files\Microvirt\MEmu\MEmu.exe", r"D:\Program Files\Microvirt\MEmu\MEmu.exe"],
            },
            Nox => Facts {
                key: "nox", name: "Nox", port: 62001, windows: &["Nox.exe"], others: &["NoxVMHandle.exe"], listed_as: &["Nox"],
                places: &[r"C:\Program Files\Nox\bin\Nox.exe", r"C:\Program Files (x86)\Nox\bin\Nox.exe"],
            },
            Mumu => Facts {
                key: "mumu", name: "MuMu Player", port: 16384, windows: &["MuMuPlayer.exe", "MuMuNxDevice.exe", "MuMuPlayer"],
                others: &["MuMuVMMHeadless.exe", "MuMuNxMain.exe"], listed_as: &["MuMu", "MuMuPlayer"],
                places: &[r"C:\Program Files\Netease\MuMuPlayer-12.0\shell\MuMuPlayer.exe", r"C:\Program Files\Netease\MuMu Player 12\shell\MuMuPlayer.exe",
                    r"C:\Program Files\Netease\MuMuPlayer\nx_main\MuMuNxMain.exe", "/Applications/MuMuPlayer.app"],
            },
            Waydroid => Facts {
                key: "waydroid", name: "Waydroid", port: 5555, windows: &[], others: &[], listed_as: &[],
                places: &["/usr/bin/waydroid", "/usr/local/bin/waydroid"],
            },
            Other => Facts { key: "other", name: "Other", port: 5555, windows: &[], others: &[], listed_as: &[], places: &[] },
        }
    }

    /// The value of the setting EMULATOR_SELECTION.
    pub fn key(self) -> &'static str {
        self.facts().key
    }

    pub fn name(self) -> &'static str {
        self.facts().name
    }

    pub fn default_port(self) -> u16 {
        self.facts().port
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key.trim().to_lowercase())
    }

    fn is_window(self, p: &Proc) -> bool {
        self.facts().windows.iter().any(|n| n.eq_ignore_ascii_case(&p.name))
    }

    fn owns(self, p: &Proc) -> bool {
        self.is_window(p) || self.facts().others.iter().any(|n| n.eq_ignore_ascii_case(&p.name))
    }

    /// Its window or its machine is there. BlueStacks' helper by the clock runs without any window, so it does not count.
    pub(crate) fn runs_as(self, p: &Proc) -> bool {
        self.owns(p) && !p.name.eq_ignore_ascii_case("BlueStacksServices.exe")
    }
}

/// An installed emulator.
#[derive(Clone, Debug, PartialEq)]
pub struct Emulator {
    pub kind: Kind,
    pub exe: PathBuf,
    /// BlueStacks' settings file
    pub conf: Option<PathBuf>,
}

/// One window (instance) of an emulator.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// what its emulator calls it: a number, or a name like Pie64
    pub id: String,
    pub title: String,
    pub host: String,
    pub port: u16,
    pub running: bool,
    pids: Vec<u32>,
}

/// What the parts below need from the computer; tests use a made-up one.
pub(crate) trait Pc {
    fn processes(&self) -> Vec<Proc>;
    fn started(&self, pid: u32) -> Option<f64>;
    fn command(&self, pid: u32) -> Option<Vec<String>>;
    fn listening(&self) -> HashMap<u16, u32>;
    fn answers(&self, port: u16) -> bool;
    fn end(&self, pid: u32, hard: bool);
    fn open(&self, c: &Open) -> std::io::Result<()>;
    /// Run one of the emulator's own command line tools and give what it printed.
    fn tool(&self, exe: &Path, args: &[&str], limit: f64) -> Option<String>;
    fn wait(&self, seconds: f64) -> Res<()>;
}

/// The real computer. With a `Control`, waiting ends when Stop is pressed.
pub(crate) struct ThisPc<'a>(pub Option<&'a Control>);

impl Pc for ThisPc<'_> {
    fn processes(&self) -> Vec<Proc> {
        sys::processes()
    }

    fn started(&self, pid: u32) -> Option<f64> {
        sys::started(pid)
    }

    fn command(&self, pid: u32) -> Option<Vec<String>> {
        sys::command(pid)
    }

    fn listening(&self) -> HashMap<u16, u32> {
        sys::listening()
    }

    fn answers(&self, port: u16) -> bool {
        devices::answers("127.0.0.1", port)
    }

    fn end(&self, pid: u32, hard: bool) {
        sys::end(pid, hard)
    }

    fn open(&self, c: &Open) -> std::io::Result<()> {
        sys::open(&c.exe, &c.args)
    }

    fn tool(&self, exe: &Path, args: &[&str], limit: f64) -> Option<String> {
        let mut c = core3::process::hidden(exe);
        c.args(args);
        let out = core3::process::output(c, None, limit).map(|(_, d)| String::from_utf8_lossy(&d).trim().to_string());
        if out.is_none() {
            say!("[STARTUP] {} {} gave no answer", exe.file_name().unwrap_or_default().to_string_lossy(), args.join(" "));
        }
        out
    }

    fn wait(&self, seconds: f64) -> Res<()> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
        loop {
            self.0.map_or(Ok(()), Control::check)?;
            let left = end.saturating_duration_since(std::time::Instant::now()).as_secs_f64();
            if left <= 0.0 {
                return Ok(());
            }
            sys::nap(left.min(0.2));
        }
    }
}

/// How to open a window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Open {
    pub exe: PathBuf,
    pub args: Vec<String>,
}

impl Open {
    fn new(exe: &Path, args: &[&str]) -> Open {
        Open { exe: exe.into(), args: args.iter().map(|a| a.to_string()).collect() }
    }
}

// ---- what is installed ----

/// The nearest file with this name, at most `depth` folders down.
fn file_below(folder: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    let mut level = vec![folder.to_path_buf()];
    for _ in 0..=depth {
        if let Some(p) = level.iter().map(|d| d.join(name)).find(|p| p.is_file()) {
            return Some(p);
        }
        level = level.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    }
    None
}

/// Where this emulator is, also on another drive or in a folder of the user's choice.
pub fn find(kind: Kind) -> Option<Emulator> {
    let f = kind.facts();
    // the program that opens it: a device window of MuMu does not start by itself
    let programs: Vec<&str> = f.places.iter().filter_map(|p| p.rsplit_once('\\').map(|(_, n)| n)).collect();
    let mut folders = sys::installed_in(f.listed_as).into_iter();
    let exe = folders.find_map(|d| programs.iter().find_map(|n| file_below(&d, n, 3)))
        .or_else(|| f.places.iter().map(PathBuf::from).find(|p| p.exists()))?;
    Some(Emulator { kind, exe, conf: (kind == BlueStacks).then(bluestacks_conf).flatten() })
}

/// The emulators on this computer.
pub fn installed() -> Vec<Emulator> {
    Kind::ALL.into_iter().filter_map(find).collect()
}

fn bluestacks_conf() -> Option<PathBuf> {
    let mut places = vec![PathBuf::from(if cfg!(windows) { r"C:\ProgramData\BlueStacks_nxt" } else { "/Users/Shared/Library/Application Support/BlueStacks" })];
    // its data can be on another drive
    places.extend([r"SOFTWARE\BlueStacks_nxt", r"SOFTWARE\BlueStacks_msi5"].iter().filter_map(|k| sys::registry_text(k, "UserDefinedDir")).map(PathBuf::from));
    places.into_iter().map(|p| p.join("bluestacks.conf")).find(|p| p.is_file())
}

// ---- windows and ports ----

/// `list2` of LDPlayer: number, title (may hold commas), two window handles, Android started, pid, pid of its machine,
/// and in newer versions width, height, dpi. Gives (number, title, the two pids).
fn ld_row(line: &str) -> Option<(u16, String, [u32; 2])> {
    let c: Vec<&str> = line.trim().split(',').collect();
    let number = |s: &str| s.parse::<i64>().ok();
    let row = |tail: usize| {
        let at = c.len().checked_sub(tail).filter(|at| *at >= 2)?;
        let n: Vec<i64> = c[at..].iter().map(|s| number(s)).collect::<Option<_>>()?;
        Some((c[0].parse().ok()?, c[1..at].join(","), [n[3], n[4]].map(|p| p.max(0) as u32)))
    };
    row(8).or_else(|| row(5))
}

/// The settings of BlueStacks' windows: name -> key -> value.
fn bluestacks_entries(conf: &Path) -> Vec<(String, HashMap<String, String>)> {
    let text = String::from_utf8_lossy(&std::fs::read(conf).unwrap_or_default()).into_owned();
    let mut all: Vec<(String, HashMap<String, String>)> = vec![];
    for line in text.lines() {
        let Some((id, rest)) = line.strip_prefix("bst.instance.").and_then(|l| l.split_once('.')) else { continue };
        let Some((key, value)) = rest.split_once('=') else { continue };
        let i = all.iter().position(|w| w.0 == id).unwrap_or_else(|| {
            all.push((id.into(), HashMap::new()));
            all.len() - 1
        });
        all[i].1.insert(key.into(), value.trim().trim_matches('"').into());
    }
    all
}

/// (port in its settings, port at its last start or 0) of every BlueStacks window. BlueStacks takes another port
/// when its own is in use, and writes that down.
pub(crate) fn bluestacks_ports(conf: &Path) -> Vec<(u16, u16)> {
    bluestacks_entries(conf).iter().map(|(_, w)| {
        let port = |k: &str| w.get(k).and_then(|v| v.parse().ok()).unwrap_or(0);
        (port("adb_port"), port("status.adb_port"))
    }).filter(|p| *p != (0, 0)).collect()
}

/// BlueStacks has a switch for adb. True when it is off.
pub fn bluestacks_adb_off() -> bool {
    bluestacks_conf().and_then(|c| std::fs::read(c).ok())
        .is_some_and(|t| String::from_utf8_lossy(&t).lines().any(|l| l.trim() == r#"bst.enable_adb_access="0""#))
}

impl Emulator {
    fn tool(&self, names: &[&str]) -> Option<PathBuf> {
        names.iter().map(|n| self.exe.with_file_name(n)).find(|p| p.is_file())
    }

    fn windows(&self, pc: &dyn Pc) -> Vec<Instance> {
        let here = |id: String, title: String, port: u16, pids: Vec<u32>, running: bool| Instance { id, title, host: "127.0.0.1".into(), port, running, pids };
        match self.kind {
            LdPlayer => {
                let Some(console) = self.tool(&["ldconsole.exe", "dnconsole.exe"]) else { return vec![] };
                pc.tool(&console, &["list2"], 20.0).unwrap_or_default().lines().filter_map(ld_row).map(|(n, title, pids)| {
                    let pids: Vec<u32> = pids.into_iter().filter(|p| *p > 0 && pc.started(*p).is_some()).collect();
                    here(n.to_string(), title, 5555 + 2 * n, pids.clone(), !pids.is_empty())
                }).collect()
            }
            Memu => {
                let Some(memuc) = self.tool(&["memuc.exe"]) else { return vec![] };
                pc.tool(&memuc, &["listvms"], 20.0).unwrap_or_default().lines().filter_map(|l| {
                    let c: Vec<&str> = l.trim().split(',').collect();
                    let n: u16 = c.first()?.parse().ok()?;
                    Some(here(n.to_string(), c.get(1)?.to_string(), 21503 + 10 * n, vec![], c.get(3) == Some(&"1")))
                }).collect()
            }
            BlueStacks => {
                let open = self.commands(pc);
                self.conf.iter().flat_map(|c| bluestacks_entries(c)).filter_map(|(id, w)| {
                    let port = |k: &str| w.get(k).and_then(|v| v.parse::<u16>().ok()).filter(|p| *p > 1024);
                    let pids: Vec<u32> = open.iter().filter(|(_, c)| names_window(c, &id)).map(|(p, _)| *p).collect();
                    let title = w.get("display_name").cloned().unwrap_or_else(|| id.clone());
                    Some(here(id, title, port("status.adb_port").or(port("adb_port"))?, pids.clone(), !pids.is_empty()))
                }).collect()
            }
            Nox => {
                let machines = self.exe.with_file_name("BignoxVMS");
                let mut ids: Vec<String> = std::fs::read_dir(&machines).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                ids.sort();
                let open = self.commands(pc);
                ids.into_iter().filter_map(|id| {
                    let text = std::fs::read_to_string(machines.join(&id).join(format!("{id}.vbox"))).ok()?;
                    let line = text.lines().find(|l| l.contains(r#"guestport="5555""#))?;
                    let port = line.split_once(r#"hostport=""#)?.1.split('"').next()?.parse().ok()?;
                    let pids: Vec<u32> = open.iter().filter(|(_, c)| names_window(c, &id)).map(|(p, _)| *p).collect();
                    Some(here(id.clone(), id, port, pids.clone(), !pids.is_empty()))
                }).collect()
            }
            Mumu => {
                let Some(manager) = self.tool(&["MuMuManager.exe"]) else { return vec![] };
                let answer: Value = serde_json::from_str(&pc.tool(&manager, &["info", "-v", "all"], 20.0).unwrap_or_default()).unwrap_or_default();
                // one window: the window itself; several: number -> window
                let list: Vec<&Value> = if answer.get("index").is_some() { vec![&answer] } else { answer.as_object().into_iter().flat_map(|o| o.values()).collect() };
                list.into_iter().filter_map(|w| {
                    let id = w["index"].as_str().map(String::from).or_else(|| w["index"].as_u64().map(|n| n.to_string()))?;
                    let n: u16 = id.parse().ok()?;
                    let number = |k: &str| w[k].as_u64().or_else(|| w[k].as_str()?.parse().ok());
                    let port = number("adb_port").and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(16384 + 32 * n);
                    let pids = ["pid", "headless_pid"].iter().filter_map(|k| number(k)).map(|p| p as u32).filter(|p| *p > 0).collect();
                    Some(here(id.clone(), w["name"].as_str().unwrap_or(&id).into(), port, pids, w["is_process_started"] == true))
                }).collect()
            }
            Waydroid => {
                let text = pc.tool(&self.exe, &["status"], 10.0).unwrap_or_default();
                let value = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim_matches(|c: char| c == ':' || c.is_whitespace()).to_string());
                let host = value("IP address").filter(|a| a.contains('.')).unwrap_or_else(|| "192.168.240.112".into());
                vec![Instance { host, ..here("0".into(), "Waydroid".into(), 5555, vec![], value("Session").is_some_and(|s| s == "RUNNING")) }]
            }
            Other => vec![],
        }
    }

    /// The open windows with the command each was started with.
    fn commands(&self, pc: &dyn Pc) -> Vec<(u32, Vec<String>)> {
        pc.processes().into_iter().filter(|p| self.kind.is_window(p)).map(|p| (p.pid, pc.command(p.pid).unwrap_or_default())).collect()
    }

    /// (opens this window, closes it)
    fn ways(&self, w: &Instance) -> Option<(Open, Option<Open>)> {
        let id = w.id.as_str();
        Some(match self.kind {
            LdPlayer => {
                let tool = self.tool(&["ldconsole.exe", "dnconsole.exe"])?;
                (Open::new(&tool, &["launch", "--index", id]), Some(Open::new(&tool, &["quit", "--index", id])))
            }
            Memu => {
                let tool = self.tool(&["memuc.exe"])?;
                (Open::new(&tool, &["start", "-i", id]), Some(Open::new(&tool, &["stop", "-i", id])))
            }
            Mumu => {
                let tool = self.tool(&["MuMuManager.exe"])?;
                (Open::new(&tool, &["control", "-v", id, "launch"]), Some(Open::new(&tool, &["control", "-v", id, "shutdown"])))
            }
            BlueStacks => (Open::new(&self.exe, &["--instance", id]), None),
            Nox => (Open::new(&self.exe, &[&format!("-clone:{id}")]), None),
            Waydroid => (Open::new(&self.exe, &["show-full-ui"]), Some(Open::new(&self.exe, &["session", "stop"]))),
            Other => return None,
        })
    }
}

/// Does this command line open the window with this name?
fn names_window(command: &[String], id: &str) -> bool {
    command.windows(2).any(|c| c[0] == "--instance" && c[1] == id) || command.iter().any(|a| a.strip_prefix("-clone:") == Some(id))
}

/// The windows this emulator has, open or not, with the port each one has for adb.
pub fn instances(e: &Emulator) -> Vec<Instance> {
    e.windows(&ThisPc(None))
}

// ---- the window the bot plays in ----

/// The emulator chosen in the settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    pub host: String,
    pub port: u16,
}

impl Choice {
    pub fn of(cfg: &Config) -> Choice {
        let kind = Kind::from_key(&cfg.text("EMULATOR_SELECTION")).unwrap_or(BlueStacks);
        let host = cfg.text("EMULATOR_IP").trim().to_string();
        Choice {
            kind,
            host: if host.is_empty() { "127.0.0.1".into() } else { host },
            port: cfg.text("EMULATOR_PORT").trim().parse().unwrap_or(kind.default_port()),
        }
    }
}

pub(crate) struct Own<'a> {
    pub pc: &'a dyn Pc,
    pub emulator: Option<Emulator>,
    pub kind: Kind,
    pub port: u16,
    /// ports the extra bots of the farm play on
    pub others: HashSet<u16>,
    /// this is an extra bot itself
    pub extra: bool,
}

enum Mine {
    /// several windows are open, others play in them, and nothing tells which one is this bot's
    Unsure,
    These(Vec<u32>, Option<Open>),
}

impl Own<'_> {
    fn name(&self) -> &'static str {
        self.kind.name()
    }

    /// The window on the bot's port, when the emulator can tell its windows apart.
    fn window(&self) -> Option<Instance> {
        let e = self.emulator.as_ref()?;
        if self.kind == Memu {
            // asked by its number: `listvms` is not needed for that
            let n = self.port.checked_sub(21503).filter(|d| d % 10 == 0)? / 10;
            let memuc = e.tool(&["memuc.exe"])?;
            let answer = self.pc.tool(&memuc, &["isvmrunning", "-i", &n.to_string()], 20.0).unwrap_or_default();
            let running = match answer.as_str() {
                "Running" => true,
                "Not Running" => false,
                _ => self.any(),
            };
            return Some(Instance { id: n.to_string(), title: format!("MEmu {n}"), host: "127.0.0.1".into(), port: self.port, running, pids: vec![] });
        }
        let all = e.windows(self.pc);
        let ports: Vec<(u16, u16)> = e.conf.iter().flat_map(|c| bluestacks_ports(c)).collect();
        let fits = |i: usize, w: &Instance| w.port == self.port || (ports.len() == all.len() && ports[i].0 == self.port);
        let mut mine: Vec<Instance> = all.iter().enumerate().filter(|(i, w)| fits(*i, w)).map(|(_, w)| w.clone()).collect();
        if mine.len() > 1 {
            mine.retain(|w| w.port == self.port);
        }
        let w = (mine.len() == 1).then(|| mine.remove(0))?;
        if w.running || self.kind == Waydroid {
            return Some(w);
        }
        match self.kind {
            // closed, and still something answers: another installation of the emulator plays there
            LdPlayer | Mumu => (!self.pc.answers(self.port)).then_some(w),
            // an open window that does not say its name could be this one
            _ => e.commands(self.pc).iter().all(|(_, c)| all.iter().any(|o| names_window(c, &o.id))).then_some(w),
        }
    }

    fn any(&self) -> bool {
        self.pc.processes().iter().any(|p| self.kind.runs_as(p))
    }

    fn running(&self) -> bool {
        if let Some(w) = self.window() {
            return w.running;
        }
        !self.extra && match self.mine() {
            Mine::Unsure => true,
            // not when it is only the window of another bot
            Mine::These(pids, _) => self.pc.processes().iter().any(|p| self.kind.runs_as(p) && pids.contains(&p.pid)),
        }
    }

    /// Which processes to end when the emulator can't tell its windows apart.
    fn mine(&self) -> Mine {
        let all: Vec<Proc> = self.pc.processes().into_iter().filter(|p| self.kind.owns(p)).collect();
        let windows: Vec<&Proc> = all.iter().filter(|p| self.kind.is_window(p)).collect();
        let listens = self.pc.listening();
        let own = listens.get(&self.port);
        if windows.len() > 1 {
            if let Some((w, open)) = windows.iter().find(|w| Some(&w.pid) == own).and_then(|w| Some((w, self.opened_with(w.pid)?))) {
                return Mine::These(vec![w.pid], Some(open));
            }
            if self.extra || self.others.iter().any(|p| *p != self.port) {
                return Mine::Unsure;
            }
        } else if !all.iter().any(|p| Some(&p.pid) == own)
            && self.others.iter().any(|o| *o != self.port && all.iter().any(|p| Some(&p.pid) == listens.get(o)))
        {
            return Mine::These(vec![], None); // only another bot's window is open
        }
        Mine::These(all.iter().map(|p| p.pid).collect(), None)
    }

    fn opened_with(&self, pid: u32) -> Option<Open> {
        let c = self.pc.command(pid)?;
        let (exe, args) = c.split_first()?;
        let exe = Path::new(exe);
        Some(Open { exe: if exe.is_absolute() { exe.into() } else { self.emulator.as_ref()?.exe.clone() }, args: args.to_vec() })
    }

    /// End these processes, the hard way when they don't go.
    fn end(&self, pids: &[(u32, f64)], seconds: f64) -> Res<()> {
        let mut left = pids.to_vec();
        for hard in [false, true] {
            left.iter().for_each(|p| self.pc.end(p.0, hard));
            left = self.wait_gone(left, if hard { 5.0 } else { seconds })?;
        }
        Ok(())
    }

    fn known(&self, pids: &[u32]) -> Vec<(u32, f64)> {
        pids.iter().filter_map(|p| Some((*p, self.pc.started(*p)?))).collect()
    }

    /// The ones that are still there when the time is up.
    fn wait_gone(&self, mut p: Vec<(u32, f64)>, seconds: f64) -> Res<Vec<(u32, f64)>> {
        for _ in 0..=(seconds / 0.3) as usize {
            p.retain(|(pid, began)| self.pc.started(*pid) == Some(*began));
            if p.is_empty() {
                break;
            }
            self.pc.wait(0.3)?;
        }
        Ok(p)
    }

    fn close_window(&self, w: &Instance, tool: Option<Open>) -> Res<()> {
        let pids = self.known(&w.pids);
        let Some(t) = tool else { return self.end(&pids, 20.0) };
        let args: Vec<&str> = t.args.iter().map(String::as_str).collect();
        self.pc.tool(&t.exe, &args, 60.0);
        // a hung window does not close when it is asked to
        self.end(&self.wait_gone(pids, 20.0)?, 20.0)?;
        if w.pids.is_empty() && self.window().is_some_and(|w| w.running) {
            if let Mine::These(pids, _) = self.mine() {
                self.end(&self.known(&pids), 20.0)?;
            }
        }
        Ok(())
    }

    fn open(&self, c: &Open) -> Res<()> {
        let name = self.name();
        say!("[STARTUP] Launching {name}{}", c.args.iter().fold(String::new(), |t, a| t + " " + a));
        self.pc.open(c).map_err(|e| Halt::Failed(format!("{name} could not be started: {e}")))?;
        for _ in 0..60 {
            if self.running() {
                say!("[STARTUP] Waiting for {name} ADB");
                // Android needs a while; who connects next waits for the rest of it
                for _ in 0..20 {
                    if self.pc.answers(self.port) {
                        break;
                    }
                    self.pc.wait(1.0)?;
                }
                return Ok(());
            }
            self.pc.wait(2.0)?;
        }
        Err(Halt::DeviceLost(format!("{name} did not start in time")))
    }

    fn plain(&self) -> Option<Open> {
        self.emulator.as_ref().map(|e| match self.kind {
            Waydroid => Open::new(&e.exe, &["show-full-ui"]),
            _ => Open::new(&e.exe, &[]),
        })
    }

    /// Close the window when it hangs and open it again. False when the bot can't do that for this emulator.
    pub fn restart(&self) -> Res<bool> {
        let (Some(e), Some(plain)) = (&self.emulator, self.plain()) else { return Ok(false) };
        if self.kind == Other {
            return Ok(false);
        }
        let closing = || say!("[STARTUP] Closing {} (adb unreachable)", self.name());
        let open = if let Some(w) = self.window() {
            let Some((open, close)) = e.ways(&w) else { return Ok(false) };
            if w.running {
                closing();
                self.close_window(&w, close)?;
                self.pc.wait(3.0)?;
            }
            open
        } else if self.extra {
            return Ok(false);
        } else {
            let Mine::These(pids, open) = self.mine() else {
                say!("[STARTUP] {} is unreachable, but other bots play in its other windows and it is not clear which one is \
                      this bot's: restart it by hand", self.name());
                return Ok(false);
            };
            if !pids.is_empty() {
                closing();
                self.end(&self.known(&pids), 20.0)?;
                self.pc.wait(3.0)?;
            }
            open.unwrap_or(plain)
        };
        self.open(&open)?;
        Ok(true)
    }

    /// Before the bot connects: the window is open and lets adb in. The first time, the size and the adb switch are
    /// written into the settings of BlueStacks and LDPlayer, which only works while the window is closed.
    pub fn ensure_ready(&self) -> Res<()> {
        let name = self.name();
        if self.kind == Other {
            return Ok(());
        }
        let window = self.window();
        if window.is_none() && self.extra {
            say!("[STARTUP] {name}: this bot's own window was not found, open it by hand");
            return Ok(());
        }
        let Some(e) = &self.emulator else {
            if !self.running() {
                say!("[STARTUP] {name} is not running and its install was not found: start it yourself");
            }
            return Ok(());
        };
        let ways = window.as_ref().and_then(|w| e.ways(w));
        let open = ways.as_ref().map(|w| w.0.clone()).or_else(|| self.plain());
        let start = || match &open {
            Some(o) if !self.running() => self.open(o),
            _ => Ok(()),
        };
        // BlueStacks keeps the settings of all windows in one file: an extra bot leaves it alone while one is open
        if !cfg!(windows) || !matches!(self.kind, BlueStacks | LdPlayer) || (self.extra && self.kind == BlueStacks && self.any()) {
            return start();
        }
        let id = window.as_ref().map(|w| w.id.as_str());
        let done = || state::change("emulator_config_state", [(self.kind.key().to_string(), json!(true))]).map_err(Halt::from);
        if state::part("emulator_config_state").get(self.kind.key()) == Some(&json!(true)) {
            return start();
        }
        if e.is_set_up(id, self.port) {
            done()?;
            return start();
        }
        say!("[STARTUP] {name} has not been set up for the bot yet, doing that once");
        let mut again: Vec<Open> = vec![];
        match (&window, ways) {
            (Some(w), Some((_, close @ Some(_)))) => {
                if w.running {
                    say!("[STARTUP] Closing {name} to change its settings");
                    self.close_window(w, close)?;
                }
            }
            _ => {
                let pids: Vec<u32> = self.pc.processes().iter().filter(|p| self.kind.owns(p)).map(|p| p.pid).collect();
                let windows = e.commands(self.pc);
                if windows.len() > 1 {
                    again = windows.iter().filter(|(_, c)| !id.is_some_and(|i| names_window(c, i))).filter_map(|(p, _)| self.opened_with(*p)).collect();
                }
                if !pids.is_empty() {
                    say!("[STARTUP] Closing {name} to change its settings");
                    self.end(&self.known(&pids), 20.0)?;
                }
            }
        }
        match e.set_up(id, self.port) {
            Ok(()) => say!("[STARTUP] {name} is set to 1600x900, 300 DPI, with ADB on"),
            Err(why) => say!("[STARTUP] The settings of {name} could not be changed ({why}): set 1600x900, 300 DPI and ADB there yourself"),
        }
        done()?;
        // the other windows that were open come back too; without a window of its own the bot takes the first one
        let first = if window.is_none() && !again.is_empty() { Some(again.remove(0)) } else { open };
        for o in &again {
            let _ = self.pc.open(o);
        }
        first.map_or(Ok(()), |o| self.open(&o))
    }
}

// ---- first setup ----

impl Emulator {
    fn ld_files(&self, id: Option<&str>) -> Vec<PathBuf> {
        let root = self.exe.parent().unwrap_or(Path::new("."));
        [root.to_path_buf(), root.join("vms").join("config")].iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|f| f.path()).filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let number = name.strip_suffix(".config").and_then(|n| n.strip_prefix("leidian").or(n.strip_prefix("leidan")));
            number.is_some_and(|n| id.map_or(n.starts_with(|c: char| c.is_ascii_digit()), |i| n == i))
        }).collect()
    }

    fn is_set_up(&self, id: Option<&str>, port: u16) -> bool {
        match (self.kind, id) {
            (LdPlayer, Some(_)) => {
                let files = self.ld_files(id);
                !files.is_empty() && files.iter().all(|p| {
                    let v: Value = std::fs::read(p).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
                    matches!(v["basicSettings.adbDebug"].as_i64(), Some(1 | 2)) && v["advancedSettings.resolution"] == json!({"width": 1600, "height": 900})
                        && v["advancedSettings.resolutionDpi"] == 300
                })
            }
            (BlueStacks, Some(id)) => self.conf.as_deref().and_then(|c| std::fs::read(c).ok())
                .is_some_and(|t| bluestacks_text(&t, id, port) == t),
            _ => false,
        }
    }

    fn set_up(&self, id: Option<&str>, port: u16) -> Result<(), String> {
        let save = |p: &Path, d: &[u8]| core3::paths::write_whole(p, d).or_else(|_| std::fs::write(p, d)).map_err(|e| format!("{}: {e}", p.display()));
        if self.kind == BlueStacks {
            let conf = self.conf.as_deref().ok_or("bluestacks.conf was not found")?;
            let old = std::fs::read(conf).map_err(|e| e.to_string())?;
            let first = || {
                // the first installed image is the main window
                let text = String::from_utf8_lossy(&old).into_owned();
                let list = text.lines().find_map(|l| l.strip_prefix("bst.installed_images=\""))?.split(['"', ',']).next()?.to_string();
                (!list.is_empty()).then_some(list)
            };
            let id = id.map(String::from).or_else(first).unwrap_or_else(|| "Pie64".into());
            return save(conf, &bluestacks_text(&old, &id, port));
        }
        let files = self.ld_files(id);
        if files.is_empty() {
            return Err("its settings files were not found".into());
        }
        for p in files {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let mut v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            let m = v.as_object_mut().ok_or("not a settings file")?;
            m.insert("basicSettings.adbDebug".into(), json!(1));
            m.insert("advancedSettings.resolution".into(), json!({"width": 1600, "height": 900}));
            m.insert("advancedSettings.resolutionDpi".into(), json!(300));
            save(&p, serde_json::to_string_pretty(&v).unwrap_or_default().as_bytes())?;
        }
        Ok(())
    }
}

/// bluestacks.conf with the right size, adb on, and the bot's port on this window. A window that already uses the port
/// (from its settings or because BlueStacks gave it that one) keeps its settings for it.
fn bluestacks_text(old: &[u8], id: &str, port: u16) -> Vec<u8> {
    // byte for byte, so names in any language come out as they went in
    let mut lines: Vec<String> = old.split(|b| *b == b'\n').map(|l| l.iter().map(|b| *b as char).collect()).collect();
    let mine = format!("bst.instance.{id}.");
    let has_port = lines.iter().any(|l| {
        l.strip_prefix(&mine).is_some_and(|r| ["adb_port", "status.adb_port"].iter().any(|k| r.trim_end() == format!("{k}=\"{port}\"")))
    });
    let mut set = |key: String, value: &str| {
        let start = format!("{key}=\"");
        match lines.iter_mut().find(|l| l.starts_with(&start)) {
            Some(l) => *l = format!("{start}{value}\"{}", if l.ends_with('\r') { "\r" } else { "" }),
            None => {
                let at = if lines.last().is_some_and(|l| l.is_empty()) { lines.len() - 1 } else { lines.len() };
                lines.insert(at, format!("{start}{value}\""));
            }
        }
    };
    set("bst.enable_adb_access".into(), "1");
    for (key, value) in [("dpi", "300"), ("fb_width", "1600"), ("fb_height", "900")] {
        set(format!("{mine}{key}"), value);
    }
    if !has_port {
        set(format!("{mine}adb_port"), &port.to_string());
    }
    lines.join("\n").chars().map(|c| c as u8).collect()
}

// ---- for the rest of the program ----

fn with_own<R>(ctl: Option<&Control>, c: &Choice, f: impl FnOnce(&Own) -> R) -> R {
    f(&Own { pc: &ThisPc(ctl), emulator: find(c.kind), kind: c.kind, port: c.port, others: farm::ports(), extra: farm::is_extra() })
}

/// Call before the bot connects.
pub fn ensure_ready(ctl: &Control, c: &Choice) -> Res<()> {
    with_own(Some(ctl), c, |o| o.ensure_ready())
}

/// Call after Halt::DeviceLost. False when this emulator has to be started by hand.
pub fn restart(ctl: &Control, c: &Choice) -> Res<bool> {
    with_own(Some(ctl), c, |o| o.restart())
}

/// Open the window when it is closed, without changing any settings.
pub fn start(ctl: Option<&Control>, c: &Choice) -> Res<()> {
    with_own(ctl, c, |o| {
        let Some(e) = &o.emulator else { return Err(Halt::Failed(format!("{} was not found on this computer", c.kind.name()))) };
        let w = o.window();
        if w.is_none() && o.extra || o.running() {
            return Ok(());
        }
        w.and_then(|w| e.ways(&w)).map(|w| w.0).or_else(|| o.plain()).map_or(Ok(()), |c| o.open(&c))
    })
}

/// True when the window of the chosen emulator has closed (it crashed): then waiting for adb is of no use.
pub fn is_gone(c: &Choice) -> bool {
    !matches!(c.kind, Other | Waydroid) && c.kind.facts().windows.iter().any(|w| cfg!(windows) == w.ends_with(".exe")) && with_own(None, c, |o| !o.running())
}

/// Can an extra bot on this port find its own window of this emulator?
pub(crate) fn has_window(kind: Kind, port: u16) -> bool {
    kind != Other && with_own(None, &Choice { kind, host: "127.0.0.1".into(), port }, |o| o.window().is_some())
}

#[cfg(test)]
#[path = "emulators_tests.rs"]
mod tests;
