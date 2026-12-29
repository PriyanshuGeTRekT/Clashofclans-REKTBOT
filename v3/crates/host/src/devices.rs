//! Running emulators and phones as adb sees them, and what to do when nothing answers at the port in the settings.
use crate::tools;
use crate::{emulators::{self, Kind}, farm, sys};
use core3::device::{self, Adb};
use core3::{say, Control, Frame, Halt, Res, Vision, PACKAGE};
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// the name adb gives it
    pub serial: String,
    /// words for the list in the window
    pub label: String,
    pub kind: Kind,
    /// None for a phone on a cable: it has only its serial
    pub host: Option<String>,
    pub port: Option<u16>,
    pub ready: bool,
}

/// The usual ports, eight windows of every emulator. Each one numbers its windows by a fixed step, and the names
/// have the numbers the emulators' own managers show (the first is 0).
fn known_ports() -> Vec<(u16, Kind, String)> {
    let mut all = vec![(5555, Kind::LdPlayer, "LDPlayer / BlueStacks / generic".to_string()), (7555, Kind::Mumu, "MuMu Player 6".into())];
    for n in 0..8u16 {
        let tag = if n == 0 { String::new() } else { format!(" #{n}") };
        for (port, kind, name) in [
            (16384 + 32 * n, Kind::Mumu, "MuMu Player 12"),
            (21503 + 10 * n, Kind::Memu, "MEmu"),
            (if n == 0 { 5556 } else { 5555 + 10 * n }, Kind::BlueStacks, "BlueStacks"),
            (5555 + 2 * n, Kind::LdPlayer, "LDPlayer"),
            (if n == 0 { 62001 } else { 62024 + n }, Kind::Nox, "Nox"),
        ] {
            if !all.iter().any(|a| a.0 == port) {
                all.push((port, kind, format!("{name}{tag}")));
            }
        }
    }
    all
}

pub(crate) fn answers(host: &str, port: u16) -> bool {
    (host, port).to_socket_addrs().ok().and_then(|mut a| a.next())
        .is_some_and(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(400)).is_ok())
}

/// What tells emulators with the same port apart: which of them run, and what BlueStacks wrote down itself.
#[derive(Default)]
struct Clues {
    running: Vec<Kind>,
    /// (port in the settings, port at the last start or 0) of every BlueStacks window
    bluestacks: Vec<(u16, u16)>,
}

impl Clues {
    fn now() -> Clues {
        let all = sys::processes();
        Clues {
            running: Kind::ALL.into_iter().filter(|k| all.iter().any(|p| k.runs_as(p))).collect(),
            bluestacks: emulators::find(Kind::BlueStacks).and_then(|e| e.conf).map(|c| emulators::bluestacks_ports(&c)).unwrap_or_default(),
        }
    }

    fn kind(&self, port: u16) -> Kind {
        let runs = |k| self.running.contains(&k);
        if runs(Kind::BlueStacks) && !runs(Kind::LdPlayer) && self.bluestacks.iter().any(|w| port > 1024 && (w.0 == port || w.1 == port)) {
            return Kind::BlueStacks;
        }
        // the first windows of BlueStacks 5 and LDPlayer use the same port, and so do later ones
        match shared(port) {
            Some(two) => two.into_iter().find(|k| runs(*k)).unwrap_or(two[0]),
            None => known_ports().into_iter().find(|p| p.0 == port).map_or(Kind::Other, |p| p.1),
        }
    }

    fn device(&self, serial: &str, state: &str) -> Device {
        let serial = serial.trim();
        // the number in emulator-5554 is the console, adb is one higher
        let console = serial.strip_prefix("emulator-").and_then(|n| n.parse::<u16>().ok()?.checked_add(1)).map(|p| ("127.0.0.1", p));
        let place = console.or_else(|| serial.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse().ok()?))));
        let mut label = match place {
            Some((_, p)) => known_ports().into_iter().find(|k| k.0 == p).map_or("emulator".into(), |k| k.2),
            None => "USB device".to_string(),
        };
        if state != "device" {
            label += &format!(" ({state})");
        }
        Device {
            serial: serial.into(), label, kind: place.map_or(Kind::Other, |p| self.kind(p.1)), host: place.map(|p| p.0.into()),
            port: place.map(|p| p.1), ready: state == "device",
        }
    }

    /// Where the window that had this port can be now. `None`: anywhere this emulator is. Empty: the port still belongs
    /// to a window, which is closed or still starting. Another window that answers is another village then, and the bot
    /// must never move there by itself.
    fn moved_to(&self, kind: Kind, port: u16) -> Option<Vec<u16>> {
        if kind != Kind::BlueStacks {
            // the others give every window a port of its own that never changes
            let its_own = shared(port).map_or_else(|| known_ports().iter().any(|p| p.0 == port && p.1 == kind), |two| two.contains(&kind));
            return its_own.then(Vec::new);
        }
        let all = &self.bluestacks;
        if all.is_empty() || all.iter().any(|w| w.1 == port) {
            return Some(vec![]);
        }
        if all.iter().any(|w| w.0 == port) {
            return Some(all.iter().filter(|w| w.0 == port && w.1 != 0).map(|w| w.1).collect());
        }
        if all.len() == 1 { None } else { Some(vec![]) }
    }
}

fn shared(port: u16) -> Option<[Kind; 2]> {
    match port {
        5555 => Some([Kind::LdPlayer, Kind::BlueStacks]),
        5565 => Some([Kind::BlueStacks, Kind::LdPlayer]),
        _ => None,
    }
}

/// Start the adb server. One that hangs is ended first.
pub fn start_adb() -> bool {
    if device::start_server() || (device::adb_program().is_none() && tools::get_adb() && device::start_server()) {
        return true;
    }
    for p in sys::processes().iter().filter(|p| p.name.eq_ignore_ascii_case("adb.exe") || p.name == "adb") {
        sys::end(p.pid, true);
    }
    device::start_server()
}

/// Everything adb can reach on this computer, also emulators that did not register with it. Takes a second or two.
pub fn scan() -> Vec<Device> {
    look_around(&Clues::now())
}

fn look_around(clues: &Clues) -> Vec<Device> {
    let mut ports: Vec<u16> = known_ports().iter().map(|p| p.0).collect();
    for p in clues.bluestacks.iter().flat_map(|w| [w.0, w.1]).filter(|p| *p > 1024) {
        if !ports.contains(&p) {
            ports.push(p);
        }
    }
    // adb needs seconds to find out that nobody is there, a plain connection does not
    let open: Vec<u16> = std::thread::scope(|s| {
        let all: Vec<_> = ports.iter().map(|&p| (p, s.spawn(move || answers("127.0.0.1", p)))).collect();
        all.into_iter().filter_map(|(p, t)| t.join().unwrap_or(false).then_some(p)).collect()
    });
    let known = device::devices();
    for p in open.iter().filter(|p| !known.iter().any(|(s, _)| *s == format!("emulator-{}", **p - 1))) {
        let _ = device::host(&format!("connect:127.0.0.1:{p}"), 3.0);
    }
    let mut found = vec![];
    for (serial, state) in device::devices() {
        if state != "offline" {
            found.push(clues.device(&serial, &state));
        } else if serial.contains(':') {
            let _ = device::host(&format!("disconnect:{serial}"), 3.0);
        }
    }
    found
}

fn has_game(serial: &str) -> bool {
    use std::io::Read;
    let mut text = String::new();
    device::service(serial, &format!("shell:pm path {PACKAGE}"), 8.0).and_then(|mut s| s.read_to_string(&mut text)).is_ok() && text.contains("package:")
}

/// The port the chosen emulator answers on when it is not the one in the settings. Only when there is no doubt: its
/// window moved, and one window answers or only one has the game. `taken`: ports of other bots.
pub fn find_port(kind: Kind, wrong: u16, taken: &[u16]) -> Option<u16> {
    let clues = Clues::now();
    pick_port(&clues, kind, wrong, taken, || look_around(&clues), has_game)
}

fn pick_port(clues: &Clues, kind: Kind, wrong: u16, taken: &[u16], look: impl FnOnce() -> Vec<Device>, game: impl Fn(&str) -> bool) -> Option<u16> {
    let allowed = clues.moved_to(kind, wrong);
    if allowed.as_ref().is_some_and(Vec::is_empty) {
        return None;
    }
    let mut found: Vec<(String, u16)> = look().into_iter().filter(|d| d.ready && d.kind == kind).filter_map(|d| Some((d.serial, d.port?)))
        .filter(|(_, p)| *p != wrong && !taken.contains(p) && allowed.as_ref().is_none_or(|a| a.contains(p))).collect();
    if found.len() > 1 {
        found.retain(|(s, _)| game(s));
    }
    let port = found.first()?.1;
    found.iter().all(|f| f.1 == port).then_some(port)
}

/// Emulators change their port (BlueStacks after a restart, others when their windows are copied). Use the new one and
/// keep it in the settings. An extra bot belongs to one window and never moves.
fn use_other_port(adb: &Adb, kind: Kind) -> bool {
    let here = adb.address().rsplit_once(':').is_some_and(|(h, _)| matches!(h, "127.0.0.1" | "localhost"));
    let Some(wrong) = adb.port().parse().ok().filter(|_| here && !farm::is_extra()) else { return false };
    let taken: Vec<u16> = farm::parse(&core3::config::load(None).text("SMART_FARM_INSTANCES")).0.iter().map(|e| e.port).collect();
    let Some(port) = find_port(kind, wrong, &taken) else { return false };
    say!("[ADB] Nothing answers at port {wrong}, but the emulator is at port {port}. Using that one from now on");
    adb.set_port(&port.to_string());
    if let Err(e) = core3::config::change("EMULATOR_PORT", port.to_string().into(), None) {
        say!("[ADB] The new port could not be saved: {e}");
    }
    true
}

/// Connect to the emulator and wait until Android answers. Says every 15 seconds what is wrong, and at the end what
/// to do about it. The port in the settings may have changed afterwards.
pub fn wait_ready(ctl: &Control, adb: &Adb, kind: Kind, seconds: f64) -> Res<String> {
    let start = Instant::now();
    let since = || start.elapsed().as_secs_f64();
    let (mut next_look, mut next_word) = (12f64.min(seconds / 3.0), 0.0);
    say!("[ADB] Waiting up to {seconds} s for the emulator at {}", adb.address());
    while since() < seconds {
        ctl.check()?;
        let address = adb.address();
        let _ = device::host(&format!("connect:{address}"), 10.0);
        let all = device::devices();
        if let Some(serial) = adb.ready(&all) {
            say!("[ADB] Target device ready");
            return Ok(serial);
        }
        let state = all.iter().find(|(s, _)| *s == address).map(|(_, s)| s.as_str());
        if since() > next_look && !matches!(state, Some("offline" | "unauthorized")) {
            next_look = since() + 30.0;
            if use_other_port(adb, kind) {
                next_word = 0.0;
                continue;
            }
        }
        if since() >= next_word {
            let left = (seconds - since()) as i64;
            match state {
                Some("unauthorized") => say!("[ADB] Device unauthorized - accept the USB debugging prompt ({left} s left)"),
                Some("offline") => say!("[ADB] Device offline - waiting for it to come back ({left} s left)"),
                _ => say!("[ADB] Nothing answering at {address} yet ({left} s left)"),
            }
            next_word = since() + 15.0;
        }
        for _ in 0..20 {
            ctl.check()?;
            sys::nap(0.1);
        }
    }
    let address = adb.address();
    let others: Vec<String> = scan().into_iter().filter(|d| d.ready && d.serial != address).map(|d| d.serial).collect();
    let hint = if kind == Kind::BlueStacks && emulators::bluestacks_adb_off() {
        "ADB is switched off in BlueStacks: Settings, Advanced, Android Debug Bridge. Switch it on and restart BlueStacks.".to_string()
    } else if others.is_empty() {
        "Start the emulator (and enable ADB in its settings), or check the emulator and port in Settings.".into()
    } else {
        format!("adb can see: {} - pick that emulator/port in Settings.", others.join(", "))
    };
    let text = format!("No emulator answered at {address} within {seconds} s. {hint}");
    say!("[ADB] {text}");
    Err(Halt::DeviceLost(text))
}

/// For the connection test: None when this is the home village, else the picture that shows what the bot sees
/// instead (another language, a window, a black screen).
pub fn check_home(v: &Vision, f: &Frame) -> Option<PathBuf> {
    if v.is_home(f) {
        return None;
    }
    let path = core3::paths::data("logs/home_not_recognised.png");
    let _ = path.parent().map(std::fs::create_dir_all);
    if let Err(e) = f.save(&path) {
        say!("[CRB] The picture could not be saved: {e}");
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    fn clues(running: &[Kind], bluestacks: &[(u16, u16)]) -> Clues {
        Clues { running: running.to_vec(), bluestacks: bluestacks.to_vec() }
    }

    #[test]
    fn eight_windows_of_every_emulator() {
        let all = known_ports();
        let label = |p: u16| all.iter().find(|a| a.0 == p).map(|a| (a.1, a.2.as_str()));
        assert_eq!(label(16448), Some((Mumu, "MuMu Player 12 #2")));
        assert_eq!(label(21513), Some((Memu, "MEmu #1")));
        assert_eq!(label(62025), Some((Nox, "Nox #1")));
        assert_eq!(label(5557), Some((LdPlayer, "LDPlayer #1")));
        assert_eq!(label(5575), Some((BlueStacks, "BlueStacks #2")));
        let mut ports: Vec<u16> = all.iter().map(|a| a.0).collect();
        ports.sort();
        ports.dedup();
        assert_eq!(ports.len(), all.len());
    }

    #[test]
    fn names_from_adb() {
        let c = clues(&[BlueStacks], &[(5555, 5585)]);
        let d = c.device("emulator-5554", "device");
        assert_eq!((d.kind, d.port, d.ready), (BlueStacks, Some(5555), true));
        assert_eq!(c.device("127.0.0.1:5585", "device").kind, BlueStacks);
        assert_eq!(clues(&[], &[]).device("127.0.0.1:5555", "device").kind, LdPlayer);
        assert_eq!(clues(&[LdPlayer, BlueStacks], &[(5555, 5555)]).device("127.0.0.1:5555", "device").kind, LdPlayer);
        let phone = c.device("R58M123", "unauthorized");
        assert_eq!((phone.kind, phone.port, phone.ready, phone.label.as_str()), (Other, None, false, "USB device (unauthorized)"));
        assert_eq!(c.device("192.168.240.112:5555", "device").host.as_deref(), Some("192.168.240.112"));
        assert_eq!(c.device("emulator-x", "device").port, None);
    }

    fn pick(c: &Clues, kind: Kind, wrong: u16, taken: &[u16], answering: &[u16], game: &[u16]) -> Option<u16> {
        let look = || answering.iter().map(|p| c.device(&format!("127.0.0.1:{p}"), "device")).collect();
        pick_port(c, kind, wrong, taken, look, |s| game.iter().any(|p| s.ends_with(&format!(":{p}"))))
    }

    #[test]
    fn a_window_that_moved_is_found() {
        // BlueStacks took 5585 because 5555 was in use
        let one = clues(&[BlueStacks], &[(5555, 5585)]);
        assert_eq!(pick(&one, BlueStacks, 5555, &[], &[5585], &[]), Some(5585));
        assert_eq!(pick(&one, BlueStacks, 5555, &[5585], &[5585], &[]), None, "another bot plays there");
        // the settings have a port BlueStacks never had
        assert_eq!(pick(&one, BlueStacks, 5556, &[], &[5585], &[]), Some(5585));
        // MEmu with a port that is not one of its own
        let memu = clues(&[Memu], &[]);
        assert_eq!(pick(&memu, Memu, 5555, &[], &[21513], &[]), Some(21513));
        assert_eq!(pick(&memu, Memu, 5555, &[], &[21503, 21513], &[21513]), Some(21513), "only one has the game");
        assert_eq!(pick(&memu, Memu, 5555, &[], &[21503, 21513], &[21503, 21513]), None);
    }

    #[test]
    fn never_moves_to_another_village() {
        // its own window is closed or still starting; the one that answers is somebody else's
        let two = clues(&[BlueStacks], &[(5555, 5555), (5565, 5565)]);
        assert_eq!(pick(&two, BlueStacks, 5555, &[], &[5565], &[5565]), None);
        assert_eq!(pick(&two, BlueStacks, 5556, &[], &[5565], &[5565]), None);
        let memu = clues(&[Memu], &[]);
        assert_eq!(pick(&memu, Memu, 21503, &[], &[21513], &[21513]), None);
        assert_eq!(pick(&clues(&[LdPlayer], &[]), LdPlayer, 5555, &[], &[5557], &[5557]), None);
    }
}
