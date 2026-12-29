//! A made-up computer: no program is started or closed here.
use super::*;
use std::cell::RefCell;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Debug, PartialEq)]
struct Running {
    pid: u32,
    name: String,
    command: Vec<String>,
    port: Option<u16>,
    /// LDPlayer: the number of its window
    window: Option<u16>,
}

#[derive(Default)]
struct World {
    all: Vec<Running>,
    last: u32,
    opened: Vec<String>,
    tools: Vec<String>,
    /// windows that do not close when they are asked to
    hung: Vec<u16>,
    /// after so many answers the tools of the emulator give none any more
    answers: Option<usize>,
    seconds: f64,
    /// ports are not known, and command lines are not told
    dumb: bool,
}

struct Fake(RefCell<World>, PathBuf);

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

impl Fake {
    /// An installed emulator with these files, all empty.
    fn new(folder: &str, files: &[&str]) -> Fake {
        let dir = std::env::temp_dir().join(format!("crb-emu-{}-{folder}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in files {
            std::fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            std::fs::write(dir.join(f), "").unwrap();
        }
        Fake(RefCell::new(World { last: 100, ..Default::default() }), dir)
    }

    fn add(&self, name: &str, args: &[&str], port: Option<u16>, window: Option<u16>) -> u32 {
        let mut w = self.0.borrow_mut();
        w.last += 1;
        let pid = w.last;
        let exe = self.1.join(name).to_string_lossy().into_owned();
        w.all.push(Running { pid, name: name.into(), command: std::iter::once(exe).chain(args.iter().map(|a| a.to_string())).collect(), port, window });
        pid
    }

    fn ld(&self, n: u16) {
        self.add("dnplayer.exe", &[&n.to_string()], None, Some(n));
        self.add("Ld9BoxHeadless.exe", &[], Some(5555 + 2 * n), Some(n));
    }

    fn blue(&self, id: &str) -> u32 {
        self.add("HD-Player.exe", &["--instance", id], Some(if id == "Pie64" { 5555 } else { 5565 }), None)
    }

    fn pids(&self, window: u16) -> Vec<u32> {
        self.0.borrow().all.iter().filter(|p| p.window == Some(window)).map(|p| p.pid).collect()
    }

    fn all(&self) -> Vec<u32> {
        self.0.borrow().all.iter().map(|p| p.pid).collect()
    }

    fn opened(&self) -> Vec<String> {
        self.0.borrow().opened.clone()
    }

    fn own(&self, kind: Kind, exe: &str, port: u16) -> Own<'_> {
        let conf = Some(self.1.join("bluestacks.conf")).filter(|c| kind == BlueStacks && c.is_file());
        Own { pc: self, emulator: Some(Emulator { kind, exe: self.1.join(exe), conf }), kind, port, others: HashSet::new(), extra: false }
    }
}

impl Pc for Fake {
    fn processes(&self) -> Vec<Proc> {
        self.0.borrow().all.iter().map(|p| Proc { pid: p.pid, name: p.name.clone() }).collect()
    }

    fn started(&self, pid: u32) -> Option<f64> {
        self.0.borrow().all.iter().any(|p| p.pid == pid).then_some(pid as f64)
    }

    fn command(&self, pid: u32) -> Option<Vec<String>> {
        let w = self.0.borrow();
        w.all.iter().find(|p| p.pid == pid && !w.dumb).map(|p| p.command.clone())
    }

    fn listening(&self) -> HashMap<u16, u32> {
        let w = self.0.borrow();
        w.all.iter().filter(|_| !w.dumb).filter_map(|p| Some((p.port?, p.pid))).collect()
    }

    fn answers(&self, port: u16) -> bool {
        self.0.borrow().all.iter().any(|p| p.port == Some(port))
    }

    fn end(&self, pid: u32, hard: bool) {
        let mut w = self.0.borrow_mut();
        let hung = w.hung.clone();
        w.all.retain(|p| p.pid != pid || (!hard && p.window.is_some_and(|n| hung.contains(&n))));
    }

    fn open(&self, c: &Open) -> std::io::Result<()> {
        let name = c.exe.file_name().unwrap().to_string_lossy().into_owned();
        let args: Vec<&str> = c.args.iter().map(String::as_str).collect();
        self.0.borrow_mut().opened.push(format!("{name} {}", args.join(" ")).trim().to_string());
        let number = || args.last().unwrap().parse().unwrap();
        match name.as_str() {
            "ldconsole.exe" => self.ld(number()),
            "dnplayer.exe" => self.ld(0),
            "memuc.exe" => drop(self.add("MEmu.exe", &[], Some(21503 + 10 * number()), Some(number()))),
            "HD-Player.exe" => drop(self.blue(args.last().copied().unwrap_or("Pie64"))),
            _ => drop(self.add(&name, &args, None, None)),
        }
        Ok(())
    }

    fn tool(&self, exe: &Path, args: &[&str], _: f64) -> Option<String> {
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        let mut w = self.0.borrow_mut();
        w.tools.push(format!("{name} {}", args.join(" ")));
        if let Some(n) = &mut w.answers {
            *n = n.checked_sub(1)?;
        }
        let of = |w: &World, n: u16| w.all.iter().filter(|p| p.window == Some(n)).map(|p| p.pid as i64).collect::<Vec<_>>();
        let number = args.last()?.parse().unwrap_or(0);
        match (name.as_str(), args[0]) {
            ("ldconsole.exe", "list2") => Some(["LDPlayer", "second, with a comma", "LDPlayer-2"].iter().enumerate().map(|(i, title)| {
                let p = of(&w, i as u16);
                let p = if p.is_empty() { [-1, -1] } else { [p[0], p[1]] };
                format!("{i},{title},0,0,{},{},{},1600,900,300\n", (p[0] > 0) as u8, p[0], p[1])
            }).collect()),
            ("memuc.exe", "isvmrunning") => Some(if of(&w, number).is_empty() { "Not Running" } else { "Running" }.into()),
            (_, "quit" | "stop") => {
                if !w.hung.contains(&number) {
                    w.all.retain(|p| p.window != Some(number));
                }
                Some("SUCCESS".into())
            }
            _ => None,
        }
    }

    fn wait(&self, seconds: f64) -> Res<()> {
        self.0.borrow_mut().seconds += seconds;
        Ok(())
    }
}

/// `bot.config` is one file for all of these.
fn fresh() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    core3::testing::use_repo();
    let _ = std::fs::remove_file(core3::paths::data("bot.config"));
    one
}

fn ldplayer(folder: &str) -> Fake {
    let f = Fake::new(folder, &["ldconsole.exe", "dnplayer.exe"]);
    std::fs::create_dir_all(f.1.join("vms/config")).unwrap();
    for n in 0..3 {
        std::fs::write(f.1.join(format!("vms/config/leidian{n}.config")), json!({"basicSettings.adbDebug": 0, "mine": n}).to_string()).unwrap();
    }
    f
}

fn ld_setting(f: &Fake, n: usize, key: &str) -> Value {
    serde_json::from_slice::<Value>(&std::fs::read(f.1.join(format!("vms/config/leidian{n}.config"))).unwrap()).unwrap()[key].clone()
}

#[test]
fn rows_of_both_versions_of_ldplayer() {
    assert_eq!(ld_row("0,LDPlayer,2032678,1704928,1,71,72"), Some((0, "LDPlayer".into(), [71, 72])));
    assert_eq!(ld_row("1,LDPlayer-1,0,0,0,-1,-1"), Some((1, "LDPlayer-1".into(), [0, 0])));
    assert_eq!(ld_row("2,a,b,132,264,1,71,72,1600,900,300"), Some((2, "a,b".into(), [71, 72])));
    assert_eq!(ld_row("some error"), None);
}

#[test]
fn a_recovery_restarts_only_its_own_window() {
    for hung in [false, true] {
        let f = ldplayer(if hung { "ld-hung" } else { "ld-own" });
        (0..3).for_each(|n| f.ld(n));
        let before = [f.pids(0), f.pids(1), f.pids(2)];
        if hung {
            f.0.borrow_mut().hung.push(1);
        }
        assert_eq!(f.own(LdPlayer, "dnplayer.exe", 5557).restart(), Ok(true));
        assert_eq!((f.pids(0), f.pids(2)), (before[0].clone(), before[2].clone()));
        assert!(f.pids(1).len() == 2 && !f.pids(1).contains(&before[1][0]));
        assert_eq!(f.all().len(), 6, "no old window and no old machine is left");
        assert_eq!(f.opened(), ["ldconsole.exe launch --index 1"]);
    }
}

#[test]
fn a_tool_that_stops_answering_never_costs_another_window() {
    let _one = fresh();
    for answers in 1..4 {
        let f = ldplayer("ld-mute");
        (0..2).for_each(|n| f.ld(n));
        let before = f.pids(0);
        f.0.borrow_mut().answers = Some(answers);
        let mut own = f.own(LdPlayer, "dnplayer.exe", 5557);
        own.others = HashSet::from([5555]);
        let _ = own.restart();
        f.0.borrow_mut().answers = Some(answers);
        let _ = own.ensure_ready();
        assert_eq!(f.pids(0), before, "after {answers} answers");
    }
}

#[test]
fn the_first_setup_leaves_other_windows_alone() {
    let _one = fresh();
    let f = ldplayer("ld-setup");
    (0..2).for_each(|n| f.ld(n));
    let before = [f.pids(0), f.pids(1)];
    let own = f.own(LdPlayer, "dnplayer.exe", 5557);
    own.ensure_ready().unwrap();
    if !cfg!(windows) {
        return;
    }
    assert_eq!(f.pids(0), before[0]);
    assert_ne!(f.pids(1), before[1]);
    assert_eq!([0, 1, 2].map(|n| ld_setting(&f, n, "basicSettings.adbDebug")), [json!(0), json!(1), json!(0)]);
    assert_eq!((ld_setting(&f, 1, "advancedSettings.resolutionDpi"), ld_setting(&f, 1, "mine")), (json!(300), json!(1)));
    // set up already: nothing is closed, also when the bot does not remember it
    let _ = std::fs::remove_file(core3::paths::data("bot.config"));
    let now = f.pids(1);
    own.ensure_ready().unwrap();
    assert_eq!(f.pids(1), now);
}

#[test]
fn opens_its_own_window_while_another_is_open() {
    let _one = fresh();
    let f = ldplayer("ld-open");
    f.ld(0);
    state::change("emulator_config_state", [("ldplayer".to_string(), json!(true))]).unwrap();
    f.own(LdPlayer, "dnplayer.exe", 5559).ensure_ready().unwrap();
    assert_eq!((f.pids(0).len(), f.pids(1).len(), f.pids(2).len()), (2, 0, 2));
}

#[test]
fn an_extra_bot_without_a_window_touches_nothing() {
    let _one = fresh();
    let f = ldplayer("ld-extra");
    f.ld(0);
    let before = f.all();
    let mut own = f.own(LdPlayer, "dnplayer.exe", 5575);
    own.extra = true;
    assert_eq!(own.restart(), Ok(false));
    own.ensure_ready().unwrap();
    assert_eq!((f.all(), f.opened().len()), (before, 0));
}

#[test]
fn another_installation_on_the_port_is_not_ours() {
    let f = ldplayer("ld-other");
    f.add("dnplayer.exe", &[], Some(5555), None);
    assert_eq!(f.own(LdPlayer, "dnplayer.exe", 5555).window(), None);
    assert!(f.own(LdPlayer, "dnplayer.exe", 5557).window().is_some());
}

#[test]
fn memu_is_driven_by_its_number() {
    let f = Fake::new("memu", &["memuc.exe", "MEmu.exe"]);
    for n in 0..2 {
        f.add("MEmu.exe", &[], Some(21503 + 10 * n), Some(n));
    }
    let before = f.pids(0);
    let own = f.own(Memu, "MEmu.exe", 21513);
    assert_eq!(own.restart(), Ok(true));
    assert_eq!((f.pids(0), f.opened()), (before, vec!["memuc.exe start -i 1".to_string()]));
    assert!(f.0.borrow().tools.contains(&"memuc.exe stop -i 1".to_string()));
    assert_eq!(f.own(Memu, "MEmu.exe", 5555).window(), None, "not a port of MEmu");
}

#[test]
fn a_window_that_never_comes_is_a_lost_device() {
    let f = Fake::new("nothing", &["MuMuPlayer.exe"]);
    struct Dead<'a>(&'a Fake);
    impl Pc for Dead<'_> {
        fn processes(&self) -> Vec<Proc> { vec![] }
        fn started(&self, _: u32) -> Option<f64> { None }
        fn command(&self, _: u32) -> Option<Vec<String>> { None }
        fn listening(&self) -> HashMap<u16, u32> { HashMap::new() }
        fn answers(&self, _: u16) -> bool { false }
        fn end(&self, _: u32, _: bool) {}
        fn open(&self, _: &Open) -> std::io::Result<()> { Ok(()) }
        fn tool(&self, _: &Path, _: &[&str], _: f64) -> Option<String> { None }
        fn wait(&self, s: f64) -> Res<()> { self.0.wait(s) }
    }
    let pc = Dead(&f);
    let own = Own { pc: &pc, ..f.own(Mumu, "MuMuPlayer.exe", 16384) };
    assert!(matches!(own.restart(), Err(Halt::DeviceLost(_))));
    assert!((100.0..200.0).contains(&f.0.borrow().seconds));
}

const CONF: &str = "bst.installed_images=\"Pie64,Nougat64\"\r\nbst.enable_adb_access=\"0\"\r\nbst.instance.Pie64.adb_port=\"5555\"\r\nbst.instance.Pie64.display_name=\"Zwölf\"\r\n\
    bst.instance.Pie64.dpi=\"240\"\r\nbst.instance.Pie64.status.adb_port=\"5555\"\r\nbst.instance.Pie64_1.adb_port=\"5565\"\r\n";

fn bluestacks(folder: &str, conf: bool) -> Fake {
    let f = Fake::new(folder, &["HD-Player.exe"]);
    if conf {
        std::fs::write(f.1.join("bluestacks.conf"), CONF).unwrap();
    }
    f
}

#[test]
fn bluestacks_knows_its_window_with_and_without_its_settings_file() {
    for conf in [true, false] {
        let f = bluestacks("bs-port", conf);
        let (first, second) = (f.blue("Pie64"), f.blue("Pie64_1"));
        let mut own = f.own(BlueStacks, "HD-Player.exe", 5565);
        own.others = HashSet::from([5555]);
        assert_eq!(own.restart(), Ok(true), "settings file: {conf}");
        assert!(f.all().contains(&first) && !f.all().contains(&second));
        assert_eq!(f.opened(), ["HD-Player.exe --instance Pie64_1"]);
    }
}

#[test]
fn only_the_window_of_another_bot_is_open() {
    let f = bluestacks("bs-other", false);
    let other = f.blue("Pie64_1");
    let mut own = f.own(BlueStacks, "HD-Player.exe", 5555);
    own.others = HashSet::from([5565]);
    assert!(!own.running());
    assert_eq!(own.restart(), Ok(true));
    assert!(f.all().contains(&other) && f.opened() == ["HD-Player.exe"]);
}

#[test]
fn nothing_is_closed_when_it_is_not_sure() {
    let f = bluestacks("bs-unsure", true);
    let before = [f.blue("Pie64"), f.blue("Pie64_1")];
    f.0.borrow_mut().dumb = true;
    let mut own = f.own(BlueStacks, "HD-Player.exe", 5565);
    own.others = HashSet::from([5555]);
    assert_eq!(own.restart(), Ok(false));
    assert_eq!(f.all(), before);
    // without a farm nobody else plays there: all of it is started again
    own.others.clear();
    assert_eq!(own.restart(), Ok(true));
    assert!(!f.all().contains(&before[0]) && !f.all().contains(&before[1]));
}

#[test]
fn the_helper_by_the_clock_is_no_window() {
    let f = bluestacks("bs-helper", false);
    f.add("BlueStacksServices.exe", &[], None, None);
    let own = f.own(BlueStacks, "HD-Player.exe", 5556);
    assert!(!own.running());
    own.restart().unwrap();
    assert_eq!(f.opened(), ["HD-Player.exe"]);
}

#[test]
fn the_settings_of_bluestacks_change_only_where_they_must() {
    let old: Vec<u8> = CONF.as_bytes().to_vec();
    let new = String::from_utf8(bluestacks_text(&old, "Pie64", 5555)).unwrap();
    for line in ["bst.enable_adb_access=\"1\"\r\n", "bst.instance.Pie64.dpi=\"300\"\r\n", "bst.instance.Pie64.fb_width=\"1600\"", "bst.instance.Pie64.fb_height=\"900\"",
        "Zwölf", "bst.instance.Pie64_1.adb_port=\"5565\"\r\n", "bst.instance.Pie64.adb_port=\"5555\"\r\n"] {
        assert!(new.contains(line), "{line} is not in {new}");
    }
    assert_eq!(bluestacks_text(new.as_bytes(), "Pie64", 5555), new.as_bytes(), "a second time changes nothing");
    let moved = String::from_utf8(bluestacks_text(&old, "Pie64_1", 5575)).unwrap();
    assert!(moved.contains("Pie64_1.adb_port=\"5575\"") && moved.contains("Pie64.adb_port=\"5555\""));
}

#[test]
#[cfg(windows)]
fn the_first_setup_of_bluestacks_opens_the_other_window_again() {
    let _one = fresh();
    let f = bluestacks("bs-setup", true);
    (f.blue("Pie64"), f.blue("Pie64_1"));
    let own = f.own(BlueStacks, "HD-Player.exe", 5565);
    own.ensure_ready().unwrap();
    let mut opened = f.opened();
    opened.sort();
    assert_eq!(opened, ["HD-Player.exe --instance Pie64", "HD-Player.exe --instance Pie64_1"]);
    assert!(std::fs::read_to_string(f.1.join("bluestacks.conf")).unwrap().contains("Pie64_1.dpi=\"300\""));
    own.ensure_ready().unwrap();
    assert_eq!(f.opened().len(), 2, "once is enough");
}

#[test]
#[cfg(windows)]
fn an_extra_bot_does_not_close_bluestacks_for_its_settings() {
    let _one = fresh();
    let f = bluestacks("bs-extra", true);
    let first = f.blue("Pie64");
    let mut own = f.own(BlueStacks, "HD-Player.exe", 5565);
    own.extra = true;
    own.ensure_ready().unwrap();
    assert!(f.all().contains(&first) && f.opened() == ["HD-Player.exe --instance Pie64_1"]);
    assert!(std::fs::read_to_string(f.1.join("bluestacks.conf")).unwrap().contains("adb_access=\"0\""));
}

#[test]
fn what_is_installed_here_can_be_listed() {
    // only looks: whatever this computer has
    for e in installed() {
        println!("{e:?}");
        assert!(e.exe.exists() && e.kind != Other, "{e:?}");
    }
}
