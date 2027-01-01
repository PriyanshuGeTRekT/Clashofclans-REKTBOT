use super::Proc;
use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// While this lives the computer does not go to sleep by itself, and macOS does not slow the program down because its
/// window is hidden (App Nap). The screen may still go dark.
#[cfg(target_os = "macos")]
pub struct Awake(objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>);

#[cfg(target_os = "macos")]
impl Awake {
    pub fn new() -> Awake {
        use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};
        Awake(NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, ns_string!("The bot is playing")))
    }
}

#[cfg(target_os = "macos")]
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}

/// While this lives the computer does not go to sleep by itself, where systemd can be asked for it.
#[cfg(not(target_os = "macos"))]
pub struct Awake(Option<std::process::Child>);

#[cfg(not(target_os = "macos"))]
impl Awake {
    pub fn new() -> Awake {
        // tail ends with this program, so nothing is left over after a crash
        Awake(Command::new("systemd-inhibit").args(["--what=idle", "--who=Clash Rekt Bot", "--why=The bot is playing", "tail", "-f", "/dev/null"])
            .arg(format!("--pid={}", std::process::id())).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().ok())
    }
}

#[cfg(not(target_os = "macos"))]
impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            unsafe { libc::kill(-(c.id() as i32), libc::SIGTERM) };
            let _ = c.wait();
        }
    }
}

struct Row {
    pid: u32,
    name: String,
    began: f64,
}

/// Every running process, or only this one. Ended ones nobody collected yet are left out.
#[cfg(not(target_os = "macos"))]
fn table(only: Option<u32>) -> Vec<Row> {
    let text = |p: String| std::fs::read_to_string(p).unwrap_or_default();
    let boot: f64 = text("/proc/stat".into()).lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok()).unwrap_or(0.0);
    let second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let pids: Vec<u32> = match only {
        Some(p) => vec![p],
        None => std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect(),
    };
    pids.into_iter().filter_map(|pid| {
        // "123 (name, which can hold anything) S 1 ...": the start time is the 20th word after the name
        let stat = text(format!("/proc/{pid}/stat"));
        let (head, tail) = stat.rsplit_once(')')?;
        let words: Vec<&str> = tail.split_whitespace().collect();
        let began = boot + words.get(19)?.parse::<f64>().ok()? / second;
        (!matches!(words[0], "Z" | "X")).then(|| Row { pid, name: head.split_once('(').map_or("", |h| h.1).into(), began })
    }).collect()
}

#[cfg(target_os = "macos")]
fn table(only: Option<u32>) -> Vec<Row> {
    let mut c = Command::new("/bin/ps");
    c.env("LC_ALL", "C").args(["-o", "pid=,stat=,lstart=,comm="]);
    match only {
        Some(p) => c.args(["-p", &p.to_string()]),
        None => c.arg("-ax"),
    };
    let text = core3::process::output(c, None, 10.0).map(|(_, d)| d).unwrap_or_default();
    String::from_utf8_lossy(&text).lines().filter_map(row_of_ps).collect()
}

/// `  512 S    Tue Dec 29 21:15:13 2026     /Applications/BlueStacks.app/Contents/MacOS/BlueStacks`
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn row_of_ps(line: &str) -> Option<Row> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() < 8 || words[1].starts_with('Z') {
        return None;
    }
    let began = chrono::NaiveDateTime::parse_from_str(&words[2..7].join(" "), "%a %b %e %H:%M:%S %Y").ok()?
        .and_local_timezone(chrono::Local).earliest()?.timestamp() as f64;
    let path = words[7..].join(" ");
    Some(Row { pid: words[0].parse().ok()?, name: path.rsplit('/').next()?.into(), began })
}

pub fn processes() -> Vec<Proc> {
    table(None).into_iter().map(|r| Proc { pid: r.pid, name: r.name }).collect()
}

/// When a running process began, in seconds since 1970. None when there is no such process.
pub fn started(pid: u32) -> Option<f64> {
    table(Some(pid)).first().map(|r| r.began)
}

/// The command line a process was started with. macOS gives it only as one text, which can't be taken apart.
pub fn command(pid: u32) -> Option<Vec<String>> {
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = line.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    args.split_last().map(|(_, a)| a.to_vec()).filter(|a| !a.is_empty())
}

pub fn end(pid: u32, hard: bool) {
    if let Ok(pid @ 2..) = i32::try_from(pid) {
        unsafe { libc::kill(pid, if hard { libc::SIGKILL } else { libc::SIGTERM }) };
    }
}

/// Only Windows has emulators with several windows that must be told apart by their port.
pub fn listening() -> HashMap<u16, u32> {
    HashMap::new()
}

/// Start a program that goes on when the bot closes.
pub fn spawn(mut c: Command) -> std::io::Result<u32> {
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn()?;
    let pid = child.id();
    // an ended child stays in the list of processes until somebody asks for its result
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

pub fn open(exe: &Path, args: &[String]) -> std::io::Result<()> {
    spawn(opener(exe, args)).map(|_| ())
}

/// An app of macOS is opened by `open`: behind the window that is in use (-g), and what comes after --args is for the app.
/// Without --args `open` takes the options for its own, and nothing opens.
fn opener(exe: &Path, args: &[String]) -> Command {
    if exe.extension().is_none_or(|e| e != "app") {
        let mut c = Command::new(exe);
        c.args(args);
        return c;
    }
    let mut c = Command::new("/usr/bin/open");
    c.arg("-g").arg(exe);
    if !args.is_empty() {
        c.arg("--args").args(args);
    }
    c
}

pub fn installed_in(_names: &[&str]) -> Vec<PathBuf> {
    vec![]
}

pub fn registry_text(_path: &str, _value: &str) -> Option<String> {
    None
}

pub fn set_listed_version(_root: &Path, _version: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_go_to_the_app() {
        let line = |exe: &str, args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            format!("{:?}", opener(Path::new(exe), &args)).replace('"', "")
        };
        assert_eq!(line("/Applications/BlueStacks.app", &["--instance", "Pie64"]), "/usr/bin/open -g /Applications/BlueStacks.app --args --instance Pie64");
        assert_eq!(line("/Applications/MuMuPlayer.app", &[]), "/usr/bin/open -g /Applications/MuMuPlayer.app");
        assert_eq!(line("/usr/bin/waydroid", &["show-full-ui"]), "/usr/bin/waydroid show-full-ui");
    }

    #[test]
    fn a_row_of_ps() {
        let r = row_of_ps("  512 S    Tue Dec 29 21:15:13 2026     /Applications/BlueStacks.app/Contents/MacOS/BlueStacks").unwrap();
        assert_eq!((r.pid, r.name.as_str()), (512, "BlueStacks"));
        assert!(row_of_ps("  513 Z    Tue Dec 29 21:15:13 2026     (gone)").is_none());
    }
}
