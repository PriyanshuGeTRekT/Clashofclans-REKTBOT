//! The window and the icon near the clock. Closed to the tray the window is gone completely, and the program waits
//! without using any power.
use crate::{api, app::App, files, run};
use core3::{paths, say, Img};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use window::slint::winit_030::winit::event::WindowEvent;
use window::slint::winit_030::{EventResult, WinitWindowAccessor};
use window::slint::{self, CloseRequestResponse, ComponentHandle, LogicalSize};
use window::{Picture, Program, Tray, View};

pub enum Ask {
    Show,
    /// closed by the person
    Closed,
    /// the state changed: the tray menu may say something else
    Changed,
    Quit,
}

/// Asks the window for something, from any thread.
pub type Door = Box<dyn Fn(Ask) + Send + Sync>;

struct Open {
    view: Rc<View>,
    listener: u64,
    /// ends when everything the window asked for in order is done
    done: Receiver<()>,
}

struct Gui {
    app: Arc<App>,
    open: Option<Open>,
    tray: Option<Tray>,
    /// what the tray menu says now: running, paused
    last: Option<(bool, bool)>,
}

thread_local!(static GUI: RefCell<Option<Gui>> = const { RefCell::new(None) });

fn rgba(img: &Img) -> Picture {
    let d = img.d.chunks_exact(img.c).flat_map(|p| [p[2], p[1], p[0], if img.c == 4 { p[3] } else { 255 }]).collect();
    (d, img.w as u32, img.h as u32)
}

/// The program as the window sees it.
struct Behind {
    app: Arc<App>,
    listener: u64,
    /// what is saved is saved in the order it was asked for
    ordered: Mutex<Sender<Question>>,
}

struct Question {
    id: u64,
    what: String,
    body: Value,
}

fn answer(app: &Arc<App>, q: Question) {
    let a = api::ask(app, &q.what, &q.body, api::From::Window);
    let _ = slint::invoke_from_event_loop(move || with_view(|v| v.answer(q.id, a)));
}

impl Behind {
    fn new(app: &Arc<App>, listener: u64) -> (Behind, Receiver<()>) {
        let (tx, rx) = channel::<Question>();
        let (end, done) = channel::<()>();
        let a = app.clone();
        // ends with the window: then nothing can be asked any more
        let _ = std::thread::Builder::new().name("questions".into()).spawn(move || {
            rx.iter().for_each(|q| answer(&a, q));
            drop(end);
        });
        (Behind { app: app.clone(), listener, ordered: Mutex::new(tx) }, done)
    }
}

/// The window of the system for choosing pictures. It has to be asked for on the thread of the window; the files are read beside it.
fn choose(app: Arc<App>, id: u64) {
    let mut asking = rfd::AsyncFileDialog::new();
    // it belongs to our window; without one macOS hangs it on any window, which can be the one of the icon near the clock
    with_view(|v| asking = std::mem::take(&mut asking).set_parent(&v.ui.window().window_handle()));
    let asked = slint::spawn_local(async move {
        let files = asking.add_filter("Pictures", &["png", "jpg", "jpeg", "PNG", "JPG", "JPEG"]).pick_files().await.unwrap_or_default();
        let _ = std::thread::Builder::new().name("question".into()).spawn(move || {
            let mut all = vec![];
            let mut bad = None;
            for f in files.iter().take(8) {
                match std::fs::read(f.path()).map_err(|e| e.to_string()).and_then(|b| crate::report::add(&app, &b, false)) {
                    Ok(v) => all.push(v),
                    Err(e) => bad = Some(e),
                }
            }
            let a = bad.filter(|_| all.is_empty()).map_or(Ok(Value::Array(all)), Err);
            let _ = slint::invoke_from_event_loop(move || with_view(|v| v.answer(id, a)));
        });
    });
    if asked.is_err() {
        with_view(|v| v.answer(id, Err("The window for files could not be opened.".into())));
    }
}

impl Program for Behind {
    fn ask(&self, id: u64, what: &str, mut body: Value) {
        if what == "files" {
            return choose(self.app.clone(), id);
        }
        if what == "visible" {
            body["id"] = self.listener.into();
        }
        let q = Question { id, what: what.into(), body };
        if matches!(what, "visible" | "values" | "set" | "unown" | "prefs" | "order" | "words" | "list" | "daily" | "community" | "start" | "stop" | "pause" | "resume") {
            let _ = self.ordered.lock().unwrap().send(q);
        } else {
            // these can take seconds
            let app = self.app.clone();
            let _ = std::thread::Builder::new().name("question".into()).spawn(move || answer(&app, q));
        }
    }

    fn picture(&self, path: &str) -> Option<Picture> {
        if let Some(id) = path.strip_prefix("report/") {
            return Some(rgba(&crate::report::picture(&self.app, id)?));
        }
        Some(rgba(&Img::decode_with_alpha(&files::get(&format!("pic/{path}"))?.data)?))
    }

    fn scene(&self, name: &str, w: u32, h: u32, flip: bool) -> Option<Vec<u8>> {
        let whole = Img::load(&paths::app(&format!("assets/scenes/{name}.jpg")))?;
        Some(imgproc::cover(&whole, w as usize, h as usize, 0.62, flip).rgb_bytes())
    }

    fn live(&self) -> Option<Picture> {
        self.app.live_image().map(|i| rgba(&i))
    }
}

fn with_view(f: impl FnOnce(&View)) {
    let v = GUI.with(|g| g.try_borrow().ok()?.as_ref()?.open.as_ref().map(|o| o.view.clone()));
    if let Some(v) = v {
        f(&v);
    }
}

fn door(ask: Ask) {
    let _ = slint::invoke_from_event_loop(move || handle(ask));
}

fn open_window(app: &Arc<App>) -> Result<Open, String> {
    // before the first look at everything: nothing that happens in between is lost
    let listener = app.listen(|m| {
        let m = m.to_string();
        let _ = slint::invoke_from_event_loop(move || with_view(|v| v.event(&m)));
    });
    let (behind, done) = Behind::new(app, listener);
    let hello = api::ask(app, "hello", &json!({}), api::From::Window);
    let made = hello.and_then(|hello| View::new(Rc::new(behind), hello).map_err(|e| e.to_string())).and_then(|view| {
        let w = view.ui.window();
        w.set_size(LogicalSize::new(app.prefs.num("width").clamp(480.0, 4000.0) as f32, app.prefs.num("height").clamp(480.0, 3000.0) as f32));
        w.on_close_requested(|| {
            door(Ask::Closed);
            CloseRequestResponse::KeepWindowShown
        });
        // covered, minimised or on another desktop it gets no news and draws nothing
        let v = Rc::downgrade(&view);
        w.on_winit_window_event(move |_, e| {
            let seen = match e {
                WindowEvent::Occluded(hidden) => Some(!hidden),
                WindowEvent::Resized(s) => Some(s.width > 0 && s.height > 0),
                _ => None,
            };
            if let (Some(seen), Some(v)) = (seen, v.upgrade()) {
                let _ = slint::Timer::single_shot(std::time::Duration::ZERO, move || v.visible(seen));
            }
            EventResult::Propagate
        });
        view.ui.show().map_err(|e| e.to_string())?;
        // the system makes the window a moment later
        let ui = view.ui.as_weak();
        let _ = slint::spawn_local(async move {
            if let Some(ui) = ui.upgrade() {
                if let Ok(w) = ui.window().winit_window().await {
                    stay_on_screen(&w);
                }
            }
        });
        Ok(view)
    });
    match made {
        Ok(view) => {
            view.begin();
            Ok(Open { view, listener, done })
        }
        Err(e) => {
            app.forget(listener);
            Err(e)
        }
    }
}

/// What the system keeps of a screen for itself: the title of the window and a bar at the top or the bottom.
const BARS: (f64, f64) = (16.0, 96.0);

/// Size and place of a window of this size so that all of it can be seen. None when that is so already. Sizes without the
/// title bar; the screen with its place among the others.
fn fitting(at: (f64, f64), size: (f64, f64), screen: ((f64, f64), (f64, f64)), scale: f64) -> Option<((f64, f64), (f64, f64))> {
    let fit = |at: f64, size: f64, from: f64, room: f64, bars: f64| {
        let most = (room - bars * scale).max(1.0);
        let new = size.min(most);
        let end = from + room - (bars - if bars > 50.0 { 40.0 } else { 8.0 }) * scale;
        (at.min(end - new).max(from), new)
    };
    let (x, w) = fit(at.0, size.0, screen.0.0, screen.1.0, BARS.0);
    let (y, h) = fit(at.1, size.1, screen.0.1, screen.1.1, BARS.1);
    ((x - at.0).abs() > 1.0 || (y - at.1).abs() > 1.0 || (w - size.0).abs() > 1.0 || (h - size.1).abs() > 1.0).then_some(((x, y), (w, h)))
}

/// A window larger than the screen, or opened over its edge, comes back onto it.
fn stay_on_screen(w: &slint::winit_030::winit::window::Window) {
    use slint::winit_030::winit::dpi::{PhysicalPosition, PhysicalSize};
    if w.is_maximized() || w.fullscreen().is_some() {
        return;
    }
    let (Some(m), Ok(at)) = (w.current_monitor(), w.outer_position()) else { return };
    let (size, room, from) = (w.inner_size(), m.size(), m.position());
    let fit = fitting((at.x.into(), at.y.into()), (size.width.into(), size.height.into()),
        ((from.x.into(), from.y.into()), (room.width.into(), room.height.into())), w.scale_factor());
    if let Some(((x, y), (width, height))) = fit {
        let _ = w.request_inner_size(PhysicalSize::new(width, height));
        w.set_outer_position(PhysicalPosition::new(x, y));
    }
}

/// What was typed or clicked last is saved when this returns.
fn close_window(app: &App, open: Option<Open>) {
    let Some(o) = open else { return };
    o.view.closing();
    let w = o.view.ui.window();
    if !w.is_maximized() && !w.is_minimized() && !w.is_fullscreen() {
        let (width, height) = o.view.size();
        let _ = app.prefs.change(&Map::from_iter([("width".into(), width.round().into()), ("height".into(), height.round().into())]));
    }
    let _ = o.view.ui.hide();
    app.forget(o.listener);
    drop(o.view);
    let _ = o.done.recv_timeout(std::time::Duration::from_secs(2));
}

fn say_in(app: &App, s: &str) -> slint::SharedString {
    crate::words::of(&app.prefs.text("language"))[s].as_str().unwrap_or(s).into()
}

fn tray(app: &Arc<App>) -> Option<Tray> {
    let t = Tray::new().map_err(|e| say!("[WINDOW] No icon near the clock: {e}")).ok()?;
    let img = Img::decode_with_alpha(&std::fs::read(paths::app("assets/crb_icon.png")).ok()?)?;
    let (d, w, h) = rgba(&imgproc::resize(&img, 64, 64, imgproc::Interp::Area));
    t.set_picture(window::image((d, w, h)));
    t.set_open(say_in(app, "Open"));
    t.set_quit(say_in(app, "Quit"));
    let app = app.clone();
    t.on_act(move |what| match what.as_str() {
        "open" => door(Ask::Show),
        "start" if app.active() => run::stop(&app),
        "start" => {
            let _ = run::start(&app);
        }
        "pause" => {
            app.ctl.pause(!app.ctl.is_paused());
            app.changed();
        }
        "quit" => door(Ask::Quit),
        _ => {}
    });
    Some(t)
}

fn follow(app: &App, t: &Tray, on: bool, paused: bool) {
    t.set_start(say_in(app, if on { "Stop" } else { "Start" }));
    t.set_pause(say_in(app, if paused { "Resume" } else { "Pause" }));
    t.set_open(say_in(app, "Open"));
    t.set_quit(say_in(app, "Quit"));
    t.set_running(on);
    t.set_tip(format!("Clash Rekt Bot: {}", say_in(app, if !on { "Not running" } else if paused { "Paused" } else { "Running" })).into());
}

fn handle(ask: Ask) {
    let Some(app) = GUI.with(|g| g.borrow().as_ref().map(|g| g.app.clone())) else { return };
    let take = || GUI.with(|g| g.borrow_mut().as_mut().and_then(|g| g.open.take()));
    match ask {
        Ask::Changed => GUI.with(|g| {
            let mut g = g.borrow_mut();
            let Some(g) = g.as_mut() else { return };
            let now = (app.active(), app.ctl.is_paused());
            if let Some(t) = g.tray.as_ref().filter(|_| g.last != Some(now)) {
                follow(&app, t, now.0, now.1);
                g.last = Some(now);
            }
        }),
        Ask::Show => {
            let there = GUI.with(|g| g.borrow().as_ref().and_then(|g| g.open.as_ref().map(|o| o.view.clone())));
            if let Some(v) = there {
                v.ui.window().set_minimized(false);
                v.ui.window().with_winit_window(|w| w.focus_window());
                return;
            }
            match open_window(&app) {
                Ok(o) => {
                    GUI.with(|g| if let Some(g) = g.borrow_mut().as_mut() { g.open = Some(o) });
                    slint::Timer::single_shot(std::time::Duration::from_millis(200), host::update::finish_after_start);
                }
                Err(e) => {
                    say!("[WINDOW] The window could not be opened: {e}");
                    crate::without_window(&app, &e);
                }
            }
        }
        Ask::Closed => {
            let stay = app.prefs.on("tray") && GUI.with(|g| g.borrow().as_ref().is_some_and(|g| g.tray.is_some()));
            if stay {
                close_window(&app, take());
            } else {
                handle(Ask::Quit);
            }
        }
        Ask::Quit => {
            app.quitting.store(true, SeqCst);
            close_window(&app, take());
            GUI.with(|g| if let Some(g) = g.borrow_mut().as_mut() { g.tray = None });
            crate::finish(&app);
            let _ = slint::quit_event_loop();
        }
    }
}

/// Run the window until the program ends. `quiet`: begin in the tray. An error: this computer cannot show one.
pub fn run(app: &Arc<App>, quiet: bool, ready: impl FnOnce(Door)) -> Result<(), String> {
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select().map_err(|e| e.to_string())?;
    window::fonts(window::FONTS.iter().filter_map(|f| std::fs::read(paths::app(&format!("assets/{f}"))).ok()));
    let icon = tray(app);
    let show = !quiet || icon.is_none();
    GUI.with(|g| *g.borrow_mut() = Some(Gui { app: app.clone(), open: None, tray: icon, last: None }));
    handle(Ask::Changed);
    ready(Box::new(door));
    if show {
        door(Ask::Show);
    }
    let end = slint::run_event_loop_until_quit().map_err(|e| e.to_string());
    let left = GUI.with(|g| g.borrow_mut().take());
    drop(left);
    end
}

#[cfg(test)]
mod tests {
    use super::fitting;

    #[test]
    fn the_window_stays_on_the_screen() {
        let small = ((0.0, 0.0), (1024.0, 768.0));
        let ((x, y), (w, h)) = fitting((112.0, 104.0), (1280.0, 860.0), small, 1.0).unwrap();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 1024.0 && y + 40.0 + h <= 768.0, "{x} {y} {w} {h}");
        let wide = ((0.0, 0.0), (2560.0, 1440.0));
        assert_eq!(fitting((300.0, 200.0), (1280.0, 860.0), wide, 1.0), None, "it has room, so it stays where it is");
        let ((x, _), (w, _)) = fitting((1500.0, 200.0), (1280.0, 860.0), wide, 1.0).unwrap();
        assert!(w == 1280.0 && x + w <= 2560.0);
        let second = ((-1920.0, 0.0), (1920.0, 1080.0));
        let ((x, _), _) = fitting((-400.0, 10.0), (1280.0, 860.0), second, 1.0).unwrap();
        assert!((-1920.0..=-1280.0).contains(&x), "it stays on its own screen");
    }
}
