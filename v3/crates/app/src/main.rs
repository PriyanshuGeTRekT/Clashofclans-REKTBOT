//! Clash Rekt Bot. Without options it opens the window.
//!   --headless        no window, only the web page
//!   --web-port N      the page on another port
//!   --autostart       start the bot at once
//!   --quiet           begin in the tray, for the start with the computer
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod accounts;
mod api;
mod app;
mod autostart;
mod entry;
mod farm;
mod files;
mod jobs;
mod lists;
mod panel;
mod prefs;
mod report;
mod run;
#[cfg(test)]
mod sim;
mod single;
mod updates;
mod web;
mod window;
mod words;

use app::App;
use core3::{log, paths, say};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

const HELP: &str = concat!("Clash Rekt Bot ", env!("CARGO_PKG_VERSION"), ". Without options it opens the window.

  --headless      no window, only the web page
  --web-port N    the web page on another port
  --autostart     start the bot at once
  --quiet         begin in the tray
  --version       show the version
  --help          show this");

/// The text of a panic.
pub fn text_of(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "unknown".into())
}

#[cfg(target_os = "macos")]
#[global_allocator]
static MEMORY: core3::memory::Pieces = core3::memory::Pieces;

fn main() {
    core3::memory::setup();
    host::update::at_start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if has("--help") || has("-h") {
        println!("{HELP}");
        return;
    }
    if let Some(port) = args.iter().position(|a| a == "--web-port").and_then(|i| args.get(i + 1)) {
        std::env::set_var("CRB_WEB_PORT", port);
    }
    std::panic::set_hook(Box::new(|p| {
        let place = p.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        say!("[ERROR] {} ({place})", text_of(p.payload()));
    }));
    let first = match single::first() {
        Ok(Some(f)) => Some(f),
        Ok(None) => return,
        Err(e) => {
            say!("[STARTUP] Settings cannot be saved in {}: {e}", paths::data("").display());
            None
        }
    };
    let app = App::new();
    app.headless.store(has("--headless"), SeqCst);
    app.settings_changed();
    if host::farm::is_extra() {
        follow_main(&app);
    }
    if has("--autostart") {
        let _ = run::start(&app);
    }
    updates::look_soon(&app);
    if has("--headless") {
        println!("Clash Rekt Bot {} runs without a window. {}", env!("CARGO_PKG_VERSION"),
            app.web_address.lock().unwrap().clone().map_or("The page could not be opened.".into(), |a| format!("The page: {a}")));
        if let Some(f) = first {
            f.listen(|| {});
        }
        return wait_for_the_end(&app);
    }
    let a = app.clone();
    let end = window::run(&app, has("--quiet"), move |door| {
        *a.proxy.lock().unwrap() = Some(door);
        if let Some(f) = first {
            f.listen(move || if let Some(p) = &*a.proxy.lock().unwrap() { p(window::Ask::Show) });
        }
    });
    if let Err(e) = end {
        *app.proxy.lock().unwrap() = None;
        without_window(&app, &e);
        wait_for_the_end(&app);
    }
}

/// Without a window: the program runs until somebody ends it.
fn wait_for_the_end(app: &Arc<App>) {
    host::update::finish_after_start();
    while !app.quitting.load(SeqCst) {
        std::thread::park();
    }
    finish(app);
}

/// End the program from anywhere.
pub fn quit(app: &App, main: &std::thread::Thread) {
    app.quitting.store(true, SeqCst);
    if let Some(p) = &*app.proxy.lock().unwrap() {
        p(window::Ask::Quit);
    }
    main.unpark();
}

/// Stop everything before the program ends.
pub fn finish(app: &Arc<App>) {
    let extra = !host::farm::is_extra() && !host::farm::running().is_empty();
    if extra {
        app.farm.close_soon();
    }
    run::stop_and_wait(app, 10.0);
    if extra {
        app.farm.close_all();
    }
    log::end_session();
}

/// No window on this computer: show the page in the browser instead.
pub fn without_window(app: &Arc<App>, why: &str) {
    app.headless.store(true, SeqCst);
    app.settings_changed();
    say!("[WINDOW] Opening the page in your browser instead ({why})");
    if let Some(a) = app.web_address.lock().unwrap().clone() {
        let _ = open::that_detached(a);
    }
}

/// An extra bot starts, stops and closes together with the main one.
fn follow_main(app: &Arc<App>) {
    let (app, main) = (app.clone(), std::thread::current());
    let _ = std::thread::Builder::new().name("main bot".into()).spawn(move || loop {
        host::sys::nap(1.0);
        match host::farm::take_command().as_deref() {
            Some("start") => {
                let _ = run::start(&app);
            }
            Some("stop") => run::stop(&app),
            Some("close") => return quit(&app, &main),
            _ => {}
        }
    });
}
