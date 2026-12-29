//! New versions: look once a day, show them, and install them when the user says so.
use crate::app::App;
use core3::say;
use host::update::{self, Channel, Release, Way};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DAY: f64 = 86_400.0;
static FOUND: Mutex<Option<Release>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

/// People who try a preview get the next preview as well.
fn channel() -> Channel {
    if env!("CARGO_PKG_VERSION").contains('-') { Channel::Preview } else { Channel::Stable }
}

/// `asked`: the user pressed the button, so also a version that was skipped is shown.
pub fn look(app: &Arc<App>, asked: bool) -> Result<Value, String> {
    let new = update::check(channel())?.filter(|r| asked || !r.quiet);
    let v = match &new {
        Some(r) => json!({ "version": r.version, "notes": r.notes, "checked": true, "byhand": match &r.way { Way::ByHand(why) => json!(why), _ => Value::Null } }),
        None => json!({ "checked": true }),
    };
    *FOUND.lock().unwrap() = new;
    app.inner().update = v.clone();
    app.changed();
    Ok(v)
}

/// Version 2 kept a Python of several hundred megabytes beside its settings. On macOS and Linux it stays: the old start
/// file looks for it and would install version 2 again.
fn remove_old_python() {
    let crb = core3::paths::app("").join("../.crb");
    if !cfg!(windows) || !crb.join("venv/pyvenv.cfg").is_file() || crb.join("updates/journal.json").exists() || crb.join("updates/lock").exists() {
        return;
    }
    for part in ["venv", "python", "uv", "cache"] {
        let _ = std::fs::remove_dir_all(crb.join(part));
    }
    say!("[UPDATE] The Python of version 2 was removed, it is not needed any more");
}

/// Look now and then once a day, for as long as the program is open.
pub fn look_soon(app: &Arc<App>) {
    if host::farm::is_extra() {
        return;
    }
    if let Some(o) = update::last_result() {
        say!("[UPDATE] {}", o.message);
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
        host::sys::nap(20.0);
        let start = std::time::Instant::now();
        let mut tidy = false;
        loop {
            if !tidy && start.elapsed() > Duration::from_secs(900) {
                tidy = true;
                remove_old_python();
            }
            let p = update::prefs();
            let left = p.last_check + DAY - host::sys::now();
            if p.check && !(0.0..=DAY).contains(&left) {
                if let Err(e) = look(&app, false) {
                    say!("[UPDATE] The newest version could not be looked up: {e}");
                    std::thread::sleep(Duration::from_secs(3600));
                } else {
                    std::thread::sleep(Duration::from_secs(600)); // also when the time of this look can't be saved
                }
            } else {
                std::thread::sleep(Duration::from_secs_f64(left.clamp(600.0, if tidy { DAY } else { 900.0 })));
            }
        }
    });
}

/// What the page shows about updates: looked up once a day, and the version one can go back to.
pub fn choices() -> Value {
    json!({ "daily": update::prefs().check, "undo": update::undo_available() })
}

pub fn daily(on: bool) -> Result<(), String> {
    update::save_prefs(&update::Prefs { check: on, ..update::prefs() }).map_err(|e| e.to_string())
}

/// Back to the version before the last update.
pub fn undo(app: &Arc<App>) -> Result<(), String> {
    if update::undo_available().is_none() {
        return Err("There is no earlier version to go back to.".into());
    }
    if BUSY.swap(true, SeqCst) {
        return Ok(());
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("undo".into()).spawn(move || {
        host::sys::nap(0.5); // the page gets its answer first
        let going = app.active();
        say!("[UPDATE] Going back to the version before");
        crate::finish(&app);
        let why = update::undo(&[]);
        say!("[UPDATE] The version before could not be brought back: {why}");
        app.inner().update["error"] = why.into();
        app.changed();
        if going && !app.quitting.load(SeqCst) {
            let _ = crate::run::start(&app); // it was playing before
        }
        BUSY.store(false, SeqCst);
    });
    Ok(())
}

/// Download and install the version that was found. The page follows along; the program closes and opens again.
pub fn install(app: &Arc<App>) -> Result<(), String> {
    let found = FOUND.lock().unwrap().clone().ok_or("Look for updates first.")?;
    if matches!(found.way, Way::ByHand(_)) {
        return open::that_detached(&found.page).map_err(|e| e.to_string());
    }
    if BUSY.swap(true, SeqCst) {
        return Ok(());
    }
    let app = app.clone();
    let show = |app: &Arc<App>, percent: Option<u64>| {
        app.inner().update["progress"] = json!(percent);
        app.changed();
    };
    let _ = std::thread::Builder::new().name("update".into()).spawn(move || {
        app.inner().update["error"] = Value::Null;
        show(&app, Some(0));
        let mut last = 0;
        let got = update::download(&found, &mut |done, all| {
            let now = done * 100 / all.max(1);
            if now != last {
                last = now;
                show(&app, Some(now));
            }
            !app.quitting.load(SeqCst)
        });
        let mut going = false;
        let why = match got {
            Err(e) => e,
            Ok(staged) => {
                going = app.active();
                say!("[UPDATE] Installing version {}", found.version);
                crate::finish(&app);
                let args: &[String] = if going { &["--autostart".into()] } else { &[] };
                update::install_and_restart(staged, args)
            }
        };
        say!("[UPDATE] Version {} was not installed: {why}", found.version);
        show(&app, None);
        app.inner().update["error"] = why.into();
        app.changed();
        if going && !app.quitting.load(SeqCst) {
            let _ = crate::run::start(&app); // it was playing before
        }
        BUSY.store(false, SeqCst);
    });
    Ok(())
}
