//! The window: the page in the web view of the system. Closed to the tray it is gone completely, and the program waits
//! without using any power.
use crate::{api, app::App, files, run};
use imgproc::{resize, Interp};
use core3::{paths, say, Img};
use serde_json::Value;
use std::borrow::Cow;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Icon, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wry::{WebContext, WebView, WebViewBuilder};

pub enum Ask {
    /// run this in the page
    Script(String),
    Show,
    Menu(String),
    /// the state changed: the tray menu may say something else
    Changed,
    Quit,
}

/// How the page is called inside the window.
const HOME: &str = if cfg!(windows) { "http://crb.localhost/" } else { "crb://localhost/" };

struct Shown {
    view: WebView,
    window: Window,
    listener: u64,
}

struct Tray {
    icon: TrayIcon,
    start: MenuItem,
    pause: MenuItem,
}

fn picture(size: usize) -> Option<(Vec<u8>, u32)> {
    let img = Img::decode_with_alpha(&std::fs::read(paths::app("assets/crb_icon.png")).ok()?)?;
    let mut small = resize(&img, size, size, Interp::Area);
    if small.c != 4 {
        return None;
    }
    small.d.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Some((small.d, size as u32))
}

fn answer(app: &App, path: &str) -> wry::http::Response<Cow<'static, [u8]>> {
    let made = |code: u16, kind: &str, keep: bool, data: Cow<'static, [u8]>| wry::http::Response::builder().status(code).header("Content-Type", kind)
        .header("Cache-Control", if keep { "max-age=86400" } else { "no-store" }).header("X-Content-Type-Options", "nosniff").body(data).expect("plain headers");
    if path == "/live.jpg" {
        return app.live_picture().map_or_else(|| made(404, "text/plain", false, Cow::Borrowed(b"")), |p| made(200, "image/jpeg", false, p.into()));
    }
    match files::get(path) {
        Some(f) => made(200, f.kind, f.keep, f.data),
        None => made(404, "text/plain", false, Cow::Borrowed(b"Not found")),
    }
}

/// A question of the page: {id, path, body}. Answered on a thread of its own, since some take seconds.
fn asked(app: &Arc<App>, proxy: &EventLoopProxy<Ask>, listener: u64, text: &str) {
    let Ok(q) = serde_json::from_str::<Value>(text) else { return };
    let (app, proxy) = (app.clone(), proxy.clone());
    let _ = std::thread::Builder::new().name("question".into()).spawn(move || {
        let mut body = q["body"].clone();
        if q["path"] == "visible" {
            body["id"] = listener.into();
        }
        let a = api::ask(&app, q["path"].as_str().unwrap_or_default(), &body, api::From::Window);
        let (error, value) = match a {
            Ok(v) => (Value::Null, v),
            Err(e) => (e.into(), Value::Null),
        };
        let _ = proxy.send_event(Ask::Script(format!("crb.reply({},{},{})", q["id"], js(&error), js(&value))));
    });
}

/// JSON that is also safe inside a script.
fn js(v: &Value) -> String {
    v.to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

fn build(app: &Arc<App>, target: &EventLoopWindowTarget<Ask>, proxy: &EventLoopProxy<Ask>, context: &mut WebContext) -> Result<Shown, String> {
    let mut w = WindowBuilder::new().with_title("Clash Rekt Bot").with_min_inner_size(LogicalSize::new(360.0, 480.0)).with_visible(false)
        .with_inner_size(LogicalSize::new(app.prefs.num("width").clamp(360.0, 4000.0), app.prefs.num("height").clamp(480.0, 3000.0)));
    if let Some((rgba, n)) = picture(64) {
        w = w.with_window_icon(Icon::from_rgba(rgba, n, n).ok());
    }
    let window = w.build(target).map_err(|e| e.to_string())?;
    let p = proxy.clone();
    let listener = app.listen(move |m| {
        let _ = p.send_event(Ask::Script(format!("crb.event(...{})", m.replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029"))));
    });
    let dark = match app.prefs.text("theme").as_str() {
        "dark" | "contrast" => true,
        "light" => false,
        _ => window.theme() == tao::window::Theme::Dark,
    };
    let (for_files, for_questions, p) = (app.clone(), app.clone(), proxy.clone());
    let view = WebViewBuilder::new_with_web_context(context)
        .with_background_color(if dark { (18, 20, 17, 255) } else { (234, 237, 232, 255) })
        .with_custom_protocol("crb".into(), move |_, request| answer(&for_files, request.uri().path()))
        .with_ipc_handler(move |request| {
            if request.uri().to_string().starts_with(HOME) {
                asked(&for_questions, &p, listener, request.body());
            }
        })
        // only the page itself: links open in the browser through the program
        .with_navigation_handler(|url| url.starts_with(HOME))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_devtools(cfg!(debug_assertions))
        .with_url(HOME);
    let view = view.build(&window).map_err(|e| e.to_string())?;
    window.set_visible(true);
    window.set_focus();
    Ok(Shown { view, window, listener })
}

fn close(app: &App, shown: &mut Option<Shown>) {
    let Some(s) = shown.take() else { return };
    app.forget(s.listener);
    if !s.window.is_maximized() && !s.window.is_minimized() {
        let size = s.window.inner_size().to_logical::<f64>(s.window.scale_factor());
        let _ = app.prefs.change(&serde_json::Map::from_iter([("width".into(), size.width.round().into()), ("height".into(), size.height.round().into())]));
    }
    drop(s.view);
    drop(s.window);
}

fn tray(app: &App) -> Option<Tray> {
    let words = crate::words::of(&app.prefs.text("language"));
    let t = |s: &str| words[s].as_str().unwrap_or(s).to_string();
    let menu = Menu::new();
    let item = |id: &str, text: &str| MenuItem::with_id(id, t(text), true, None);
    let (open, start, pause, quit) = (item("open", "Open"), item("start", "Start"), item("pause", "Pause"), item("quit", "Quit"));
    menu.append_items(&[&open, &PredefinedMenuItem::separator(), &start, &pause, &PredefinedMenuItem::separator(), &quit]).ok()?;
    let mut b = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Clash Rekt Bot");
    if let Some((rgba, n)) = picture(32) {
        b = b.with_icon(tray_icon::Icon::from_rgba(rgba, n, n).ok()?);
    }
    Some(Tray { icon: b.build().ok()?, start, pause })
}

impl Tray {
    fn follow(&self, app: &App) {
        let words = crate::words::of(&app.prefs.text("language"));
        let t = |s: &str| words[s].as_str().unwrap_or(s).to_string();
        let (on, paused) = (app.active(), app.ctl.is_paused());
        self.start.set_text(t(if on { "Stop" } else { "Start" }));
        self.pause.set_text(t(if paused { "Resume" } else { "Pause" }));
        self.pause.set_enabled(on);
        let _ = self.icon.set_tooltip(Some(format!("Clash Rekt Bot: {}", t(if !on { "Not running" } else if paused { "Paused" } else { "Running" }))));
    }
}

/// Run the window until the program ends. `quiet`: begin in the tray.
pub fn run(app: Arc<App>, quiet: bool, ready: impl FnOnce(EventLoopProxy<Ask>)) -> ! {
    let events: EventLoop<Ask> = EventLoopBuilder::with_user_event().build();
    let proxy = events.create_proxy();
    ready(proxy.clone());
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let _ = p.send_event(Ask::Menu(e.id.0));
    })));
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
            let _ = p.send_event(Ask::Show);
        }
    }));
    let mut context = WebContext::new(Some(paths::data("webview")));
    let (mut shown, mut icon): (Option<Shown>, Option<Tray>) = (None, None);
    let mut last = (false, false);
    events.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        let mut show = false;
        match event {
            Event::NewEvents(StartCause::Init) => {
                icon = tray(&app);
                show = !quiet || icon.is_none();
            }
            Event::UserEvent(Ask::Script(s)) => {
                if let Some(w) = &shown {
                    let _ = w.view.evaluate_script(&s);
                }
            }
            Event::UserEvent(Ask::Changed) => {
                let now = (app.active(), app.ctl.is_paused());
                if let Some(i) = icon.as_ref().filter(|_| now != last) {
                    i.follow(&app);
                    last = now;
                }
            }
            Event::UserEvent(Ask::Show) => show = true,
            Event::UserEvent(Ask::Menu(id)) => match id.as_str() {
                "open" => show = true,
                "start" if app.active() => run::stop(&app),
                "start" => {
                    let _ = run::start(&app);
                }
                "pause" => {
                    app.ctl.pause(!app.ctl.is_paused());
                    app.changed();
                }
                "quit" => {
                    let _ = proxy.send_event(Ask::Quit);
                }
                _ => {}
            },
            Event::UserEvent(Ask::Quit) => {
                app.quitting.store(true, SeqCst);
                close(&app, &mut shown);
                icon = None;
                crate::finish(&app);
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if app.prefs.on("tray") && icon.is_some() {
                    close(&app, &mut shown);
                } else {
                    let _ = proxy.send_event(Ask::Quit);
                }
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => show = true,
            _ => {}
        }
        if show {
            if let Some(s) = &shown {
                s.window.set_minimized(false);
                s.window.set_focus();
            } else {
                match build(&app, target, &proxy, &mut context) {
                    Ok(s) => {
                        shown = Some(s);
                        host::update::finish_after_start();
                    }
                    Err(e) => {
                        say!("[WINDOW] The window could not be opened: {e}");
                        crate::without_window(&app, &e);
                    }
                }
            }
        }
    })
}
