//! The few things every system does in its own way: processes, open ports, starting a program, installed programs.
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "unix.rs")]
mod own;

pub use own::{command, end, installed_in, listening, open, processes, registry_text, set_listed_version, spawn, started, Awake};

#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
}

pub fn alive(pid: u32) -> bool {
    started(pid).is_some()
}

/// Seconds since 1970.
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The process that began at this time. A system gives the number of an ended process to a new one, so the
/// number alone does not tell.
pub fn same(pid: u32, began: f64) -> bool {
    started(pid).is_some_and(|s| (s - began).abs() < 2.0)
}

pub fn nap(seconds: f64) {
    std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
}

/// Wait until `done` or the time is up; the answer is what `done` said last.
pub fn until(seconds: f64, mut done: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
    loop {
        if done() {
            return true;
        }
        if std::time::Instant::now() >= end {
            return false;
        }
        nap(0.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_itself() {
        let me = std::process::id();
        let began = started(me).unwrap();
        assert!((now() - began) < 600.0 && began <= now() + 2.0, "{began}");
        assert!(same(me, began) && !same(me, began - 50.0));
        assert!(processes().iter().any(|p| p.pid == me));
        assert!(!alive(0x7fff_fff1));
        if let Some(line) = command(me) {
            assert!(line[0].contains("host"), "{line:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn knows_who_listens() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(listening().get(&l.local_addr().unwrap().port()), Some(&std::process::id()));
    }
}
