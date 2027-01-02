//! One log for everything: the session file with times, and whoever listens (the window, the web page).
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

type Listener = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Log {
    file: Option<std::fs::File>,
    listeners: Vec<Listener>,
    recent: std::collections::VecDeque<String>,
    /// lines written since the program started
    count: u64,
    /// the name a session file had that began with the first line of this run
    began: Option<String>,
}

const FILE: &str = "log-%Y-%m-%d_%H-%M.txt";

fn log() -> &'static Mutex<Log> {
    static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
    LOG.get_or_init(Default::default)
}

fn lock() -> std::sync::MutexGuard<'static, Log> {
    log().lock().unwrap_or_else(|e| e.into_inner())
}

pub fn write(text: &str) {
    let listeners = {
        let mut l = lock();
        l.began.get_or_insert_with(|| chrono::Local::now().format(FILE).to_string());
        for line in text.lines() {
            let stamped = format!("{} {line}", chrono::Local::now().format("%H:%M:%S"));
            if let Some(f) = &mut l.file {
                let _ = writeln!(f, "{stamped}");
            }
            l.recent.push_back(stamped);
            l.count += 1;
            if l.recent.len() > 5000 {
                l.recent.pop_front();
            }
        }
        l.listeners.clone()
    };
    for f in listeners {
        text.lines().for_each(|line| f(line));
    }
    if cfg!(debug_assertions) || std::env::var_os("CRB_ECHO").is_some() {
        println!("{text}");
    }
}

pub fn listen(f: impl Fn(&str) + Send + Sync + 'static) {
    lock().listeners.push(Arc::new(f));
}

/// The last lines, oldest first.
pub fn recent(n: usize) -> Vec<String> {
    let l = lock();
    l.recent.iter().skip(l.recent.len().saturating_sub(n)).cloned().collect()
}

/// Session files with a smaller name are from earlier runs of the program.
pub fn began() -> Option<String> {
    lock().began.clone()
}

pub fn count() -> u64 {
    lock().count
}

/// The lines after number `line`, and the number of the last one.
pub fn since(line: u64) -> (Vec<String>, u64) {
    let l = lock();
    let new = (l.count.saturating_sub(line) as usize).min(l.recent.len());
    (l.recent.iter().skip(l.recent.len() - new).cloned().collect(), l.count)
}

/// Start the file of this session and remove session logs older than seven days.
pub fn start_session() -> Option<std::path::PathBuf> {
    let dir = crate::paths::data("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let oldest = (chrono::Local::now() - chrono::Duration::days(6)).format("log-%Y-%m-%d").to_string();
    for e in std::fs::read_dir(&dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("log-20") && name.ends_with(".txt") && name.len() == 24 && name[..14] < oldest[..] {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let path = dir.join(chrono::Local::now().format(FILE).to_string());
    lock().file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok();
    write(&format!("[LOG] Session log started: {}", path.display()));
    Some(path)
}

pub fn end_session() {
    write("[LOG] Session log ended");
    lock().file = None;
}

/// Write a line to the log, like println!.
#[macro_export]
macro_rules! say {
    ($($a:tt)*) => { $crate::log::write(&format!($($a)*)) };
}
