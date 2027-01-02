//! The window of the program, drawn in Rust with Slint: no browser and no web view on any system.
//! The program behind it is only known as `Program`: it answers questions and sends events, all as JSON,
//! the same ones as for the page on the phone.
pub mod data;
mod act;
mod fill;

#[allow(warnings)]
#[doc(hidden)]
pub mod made {
    slint::include_modules!();
}
use data::Data;
pub use made::Tray;
use made::{App, Main, Ui};
pub use slint;
use serde_json::{json, Map, Value};
use slint::{ComponentHandle, Image, ModelRc, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// A picture: red, green, blue and alpha of every dot, width, height.
pub type Picture = (Vec<u8>, u32, u32);

pub trait Program {
    /// Do something. The answer comes later with `View::answer(id, ...)`, on the thread of the window.
    fn ask(&self, id: u64, what: &str, body: Value);
    /// A picture of the game by its path, for example templates/tabs/troop_edragon.png
    fn picture(&self, path: &str) -> Option<Picture>;
    /// What the bot sees now.
    fn live(&self) -> Option<Picture>;
    /// A picture of the drawn village, cut and scaled to this size: red, green and blue of every dot. `flip`: seen in a mirror.
    fn scene(&self, name: &str, w: u32, h: u32, flip: bool) -> Option<Vec<u8>>;
}

type Then = Box<dyn FnOnce(&Rc<View>, Result<Value, String>)>;

/// What is open and typed in the window itself.
#[derive(Default)]
struct Here {
    page: String,
    job: Option<String>,
    find: String,
    tab: String,
    filter: String,
    look: String,
    checks: Option<Value>,
    found: Option<Vec<Value>>,
    step: i32,
    later: bool,
    /// what the bot sees is shown beside the village
    live: bool,
    /// numbers changed with + and -, saved when the clicking stops
    steps: Map<String, Value>,
    /// what is being typed into the field of a setting: which one, and the text so far
    draft: Option<(String, String)>,
    dialog: Option<Dialog>,
    /// what was written so far stays when the window of the report is closed
    report: act::Report,
}

enum Dialog {
    Sure(&'static str),
    Rename { from: String, to: String },
    Goal(Map<String, Value>),
    Pick(act::Pick),
    Report,
}

pub struct View {
    me: Weak<View>,
    pub ui: Main,
    program: Rc<dyn Program>,
    d: RefCell<Data>,
    h: RefCell<Here>,
    models: fill::Models,
    waiting: RefCell<HashMap<u64, Then>>,
    counter: Cell<u64>,
    pictures: RefCell<HashMap<String, Image>>,
    lists: RefCell<HashMap<String, Value>>,
    /// the dark or light look of the system
    system_dark: Cell<bool>,
    /// the window is there and gets news
    begun: Cell<bool>,
    shown: Cell<bool>,
    /// the picture of the village that is shown: name, width, height, mirrored
    scene: RefCell<Option<(String, u32, u32, bool)>>,
    fading: Timer,
    clock: Timer,
    toast: Timer,
    stepping: Timer,
}

pub fn image(p: Picture) -> Image {
    let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(p.1, p.2);
    b.make_mut_bytes().copy_from_slice(&p.0);
    Image::from_rgba8(b)
}

fn icons() -> &'static HashMap<&'static str, &'static str> {
    static ALL: std::sync::OnceLock<HashMap<&str, &str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| include_str!("../ui/art/icons.txt").lines().filter_map(|l| l.split_once(' ')).chain([("next", "M10 6l6 6-6 6")]).collect())
}

/// The files with the letters of the window, in the folder assets.
pub const FONTS: [&str; 6] = ["Rubik-Regular.ttf", "Rubik-SemiBold.ttf", "Rubik-ExtraBold.ttf", "CRB-Headline.ttf", "Inter-Regular.ttf", "Inter-Bold.ttf"];

/// The letters of the window. `files`: the fonts of the program.
pub fn fonts(files: impl IntoIterator<Item = Vec<u8>>) {
    use slint::fontique_012::{fontique, shared_collection};
    let mut all = shared_collection();
    for f in files {
        all.register_fonts(fontique::Blob::new(std::sync::Arc::new(f)), None);
    }
    // Chinese letters in a window in another language: the font for Japanese alone has not all of them
    for (script, names) in [(*b"Hani", chinese()), (*b"Arab", &["Segoe UI", "Geeza Pro", "Noto Sans Arabic"])] {
        let ids: Vec<_> = names.iter().filter_map(|n| all.family_id(n)).collect();
        all.set_fallbacks(fontique::FallbackKey::new(fontique::Script::from_bytes(script), None), ids.into_iter());
    }
}

fn chinese() -> &'static [&'static str] {
    &["Microsoft YaHei UI", "Microsoft JhengHei UI", "PingFang SC", "PingFang TC", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "Yu Gothic UI"]
}

/// The font for a language: the one of the program, or one of the system that has its letters.
fn font(lang: &str) -> &'static str {
    let there = |names: &[&'static str]| {
        let mut all = slint::fontique_012::shared_collection();
        names.iter().find(|n| all.family_id(n).is_some()).copied()
    };
    match lang {
        "zh" => there(chinese()),
        "tw" => there(&["Microsoft JhengHei UI", "PingFang TC", "Noto Sans CJK TC", "Noto Sans TC"]),
        "ja" => there(&["Yu Gothic UI", "Meiryo UI", "Hiragino Sans", "Noto Sans CJK JP", "Noto Sans JP"]),
        "ko" => there(&["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Noto Sans KR"]),
        "ar" | "fa" => there(&["Segoe UI", "Geeza Pro", "Noto Sans Arabic"]),
        "hi" => there(&["Nirmala UI", "Kohinoor Devanagari", "Noto Sans Devanagari"]),
        "th" => there(&["Leelawadee UI", "Thonburi", "Noto Sans Thai"]),
        "vi" => there(&["Inter 18pt", "Inter"]),
        _ => None,
    }.or_else(|| there(&["Rubik", "Inter 18pt", "Inter"])).unwrap_or("")
}

/// The letters of the headlines: the family, their size beside the ones of our own headline font, and the height of a line.
fn big(lang: &str) -> (&'static str, f32, f32) {
    match lang {
        "pl" | "tr" | "ru" | "uk" => ("Rubik", 0.66, 0.9),
        "vi" | "ar" | "fa" | "hi" | "th" => (font(lang), 0.64, 1.0),
        "zh" | "tw" | "ja" | "ko" => (font(lang), 0.66, 0.95),
        _ => ("CRB Headline", 1.0, 0.8),
    }
}

impl View {
    /// `hello`: the first answer of the program, with everything.
    pub fn new(program: Rc<dyn Program>, hello: Value) -> Result<Rc<View>, slint::PlatformError> {
        let ui = Main::new()?;
        let dark = ui.get_system_dark();
        let v = Rc::new_cyclic(|me: &Weak<View>| View {
            me: me.clone(), ui, program, d: Default::default(), h: Default::default(), models: Default::default(), waiting: Default::default(),
            counter: Cell::new(0), pictures: Default::default(), lists: Default::default(), system_dark: Cell::new(dark), begun: Cell::new(false), shown: Cell::new(true),
            scene: Default::default(), fading: Timer::default(), clock: Timer::default(), toast: Timer::default(), stepping: Timer::default(),
        });
        {
            let mut d = v.d.borrow_mut();
            d.skew = hello["now"].as_f64().unwrap_or(0.0) - d.now();
            d.s = hello["state"].clone();
            d.c = hello["catalogue"].clone();
            d.j = hello["jobs"].clone();
            d.words = hello["words"].clone();
            d.updates = hello["updates"].clone();
            d.log = data::list(&hello["log"]).filter_map(|l| l.as_str().map(String::from)).collect();
        }
        v.take(&hello);
        *v.h.borrow_mut() = Here {
            page: if hello["welcome"] == true { "welcome" } else { "home" }.into(), tab: "battles".into(), filter: "all".into(), ..Default::default()
        };
        v.connect();
        v.models.give(&v.ui.global::<App>());
        v.looks();
        Ok(v)
    }

    fn connect(&self) {
        let (ui, app) = (self.ui.global::<Ui>(), self.ui.global::<App>());
        macro_rules! with {
            ($at:expr, $on:ident, |$v:ident $(, $a:ident)*| $do:expr) => {{
                let me = self.me.clone();
                $at.$on(move |$($a),*| if let Some($v) = me.upgrade() { $do });
            }};
        }
        let me = self.me.clone();
        ui.on_text(move |s| me.upgrade().and_then(|v| v.d.try_borrow().ok().map(|d| d.t(&s))).map_or(s, SharedString::from));
        ui.on_icon(|name| icons().get(name.as_str()).copied().unwrap_or("M12 20a8 8 0 1 0 0-16").into());
        with!(app, on_act, |v, what, arg| { v.commit(); v.act(&what, &arg) });
        with!(app, on_toggle, |v, key, on| { v.commit(); v.toggle(&key, on) });
        with!(app, on_enter, |v, key, _text| v.enter(&key));
        with!(app, on_choose, |v, key, i| { v.commit(); v.choose(&key, i as usize) });
        with!(app, on_step, |v, key, by| { v.commit(); v.step(&key, by as f64) });
        with!(app, on_slide, |v, key, to| { v.commit(); v.slide(&key, to as f64) });
        with!(app, on_typed, |v, what, text| v.typed(&what, &text));
        with!(app, on_options, |v, key| {
            let (all, now) = { let d = v.d.borrow(); (d.options(&key), d.chosen(&key, &v.h.borrow().filter)) };
            let a = v.ui.global::<App>();
            a.set_choice(all.iter().position(|o| o.0 == now).map_or(-1, |i| i as i32));
            a.set_choices(ModelRc::new(VecModel::from(all.into_iter().map(|o| o.1.into()).collect::<Vec<SharedString>>())));
        });
        with!(self.ui, on_resized, |v| v.room());
        with!(self.ui, on_system_look, |v| v.system_look(v.ui.get_system_dark()));
        let me = self.me.clone();
        self.ui.on_key(move |text, ctrl| me.upgrade().is_some_and(|v| v.key(&text, ctrl)));
    }

    // ---- the program ----

    fn ask(&self, what: &str, body: Value, then: impl FnOnce(&Rc<View>, Result<Value, String>) + 'static) {
        self.counter.set(self.counter.get() + 1);
        self.waiting.borrow_mut().insert(self.counter.get(), Box::new(then));
        self.program.ask(self.counter.get(), what, body);
    }

    /// The program answered a question.
    pub fn answer(&self, id: u64, answer: Result<Value, String>) {
        let then = self.waiting.borrow_mut().remove(&id);
        if let (Some(then), Some(me)) = (then, self.me.upgrade()) {
            then(&me, answer);
        }
    }

    /// Something happened: [kind, what], as for the page on the phone.
    pub fn event(&self, text: &str) {
        let Ok(Value::Array(e)) = serde_json::from_str::<Value>(text) else { return };
        let what = e.get(1).cloned().unwrap_or_default();
        match e.first().and_then(Value::as_str).unwrap_or_default() {
            "state" => {
                let Value::Object(new) = what else { return };
                let looks = {
                    let mut d = self.d.borrow_mut();
                    // the look may have been changed on the phone
                    let looks = new.get("prefs").is_some_and(|p| *p != d.s["prefs"]);
                    let language = new.get("prefs").is_some_and(|p| p["language"] != d.s["prefs"]["language"]);
                    if new.get("update").is_some_and(|u| u["version"] != d.s["update"]["version"]) {
                        self.h.borrow_mut().later = false;
                    }
                    for (k, v) in new {
                        d.s[&k] = v;
                    }
                    if language { None } else { Some(looks) }
                };
                match looks {
                    None => self.words(),
                    Some(true) => self.looks(),
                    Some(false) => self.show(),
                }
            }
            "log" => {
                if let Some(l) = what.as_str() {
                    self.log_line(l);
                }
            }
            "frame" => self.live(),
            "values" => {
                if what["account"].as_str() == self.d.borrow().account.as_deref() {
                    self.take(&what);
                    self.show();
                }
            }
            _ => {}
        }
    }

    /// The window can be seen, or it cannot: hidden it gets no news and uses no power.
    pub fn visible(&self, on: bool) {
        if self.shown.replace(on) != on {
            self.tell();
            if on {
                self.show();
            }
        }
    }

    /// The window is on the screen: from now on it wants news.
    pub fn begin(&self) {
        self.begun.set(true);
        self.tell();
    }

    fn system_look(&self, dark: bool) {
        if self.system_dark.replace(dark) != dark {
            self.looks();
        }
    }

    fn tell(&self) {
        if !self.begun.get() {
            return;
        }
        let (on, home) = (self.shown.get(), { let h = self.h.borrow(); h.page == "home" && h.live });
        self.ask("visible", json!({ "on": on, "live": home }), |_, _| {});
        self.tick();
    }

    /// The clock runs only while it can be seen.
    fn tick(&self) {
        let d = self.d.borrow();
        let on = self.shown.get() && self.h.borrow().page == "home" && d.active() && d.phase() != "paused";
        if !on {
            self.clock.stop();
        } else if !self.clock.running() {
            let (me, count) = (self.me.clone(), Cell::new(0u32));
            self.clock.start(TimerMode::Repeated, Duration::from_secs(1), move || {
                let Some(v) = me.upgrade() else { return };
                v.ui.global::<App>().set_clock(v.d.borrow().clock().into());
                count.set(count.get() + 1);
                if count.get() % 30 == 0 {
                    v.show();
                }
            });
        }
    }

    // ---- values ----

    fn take(&self, r: &Value) {
        let mut d = self.d.borrow_mut();
        if let Some(m) = r["values"].as_object() {
            d.v = m.clone();
            d.v.extend(self.h.borrow().steps.clone());
        }
        d.own = data::list(&r["own"]).filter_map(|k| k.as_str().map(String::from)).collect();
    }

    fn save(&self, values: Map<String, Value>) {
        let account = {
            let mut d = self.d.borrow_mut();
            d.v.extend(values.clone());
            d.account.clone()
        };
        self.show();
        let asked = account.clone();
        self.ask("set", json!({ "values": values, "account": account }), move |v, r| {
            let same = v.d.borrow().account == asked;
            match r {
                Ok(r) => {
                    if same {
                        v.take(&r);
                    }
                    let quiet = v.d.borrow().phase() == "stopped";
                    v.say(if quiet { "Saved" } else { "Saved. Counts from the next round" });
                }
                Err(e) => {
                    v.fail(e);
                    v.scope(asked);
                }
            }
            v.show();
        });
    }

    fn save_one(&self, key: &str, value: Value) {
        self.save(Map::from_iter([(key.to_string(), value)]));
    }

    /// Show the settings of this account, or the main ones.
    fn scope(&self, account: Option<String>) {
        self.flush();
        self.ask("values", json!({ "account": account }), move |v, r| {
            match r {
                Ok(r) => {
                    v.d.borrow_mut().account = account;
                    v.take(&r);
                }
                Err(e) => v.fail(e),
            }
            v.show();
        });
    }

    fn set_pref(&self, key: &str, value: Value) {
        self.d.borrow_mut().s["prefs"][key] = value.clone();
        self.ask("prefs", Value::Object(Map::from_iter([(key.to_string(), value)])), |v, r| if let Err(e) = r { v.fail(e) });
        if key == "language" { self.words() } else { self.looks() }
    }

    fn words(&self) {
        let lang = self.d.borrow().lang().to_string();
        self.ask("words", json!({ "language": lang }), |v, r| {
            if let Ok(w) = r {
                v.d.borrow_mut().words = w;
            }
            v.looks();
        });
    }

    // ---- small messages ----

    fn say(&self, text: &str) {
        let text = self.d.borrow().t(text);
        self.toast_now(text);
    }

    fn fail(&self, e: String) {
        self.say(&e);
    }

    fn toast_now(&self, text: String) {
        let long = text.chars().count() > 50;
        self.ui.global::<App>().set_toast(text.into());
        let me = self.me.clone();
        self.toast.start(TimerMode::SingleShot, Duration::from_millis(if long { 5000 } else { 2200 }), move || {
            if let Some(v) = me.upgrade() {
                v.ui.global::<App>().set_toast("".into());
            }
        });
    }

    fn picture(&self, path: &str) -> Image {
        if path.is_empty() {
            return Image::default();
        }
        self.pictures.borrow_mut().entry(path.into()).or_insert_with(|| self.program.picture(path).map(image).unwrap_or_default()).clone()
    }

    /// The village behind the first page. `soft`: another picture comes up slowly.
    fn scene(&self, soft: bool) {
        let size = self.ui.window().size();
        let (name, flip, h) = {
            let (h, d) = (self.h.borrow(), self.d.borrow());
            let ui = self.ui.global::<Ui>();
            if !matches!(h.page.as_str(), "home" | "welcome") || ui.get_theme() == 2 || size.width == 0 {
                return;
            }
            let rem = 16.0 * ui.get_scale() * self.ui.window().scale_factor();
            let high = size.height as f32;
            // as in pages.slint: a narrow window shows it above the numbers
            let seen = if h.page == "welcome" { (high * 0.46).min(high - 24.0 * rem) } else if self.ui.get_room() <= 760.0 { high - if high < 33.0 * rem { 5.4 } else { 17.5 } * rem } else { high };
            (format!("{}-{}", if h.page == "welcome" { "rest" } else { d.scene() }, if ui.get_theme() == 0 { "day" } else { "night" }), d.rtl(), seen.max(1.0) as u32)
        };
        let new = (name, size.width, h, flip);
        let old = self.scene.borrow().clone();
        if old.as_ref() == Some(&new) {
            return;
        }
        let a = self.ui.global::<App>();
        let same_size = old.as_ref().is_none_or(|o| (o.1, o.2, o.3) == (new.1, new.2, new.3));
        if !same_size && !soft {
            // while the window is being resized the old picture is stretched
            let me = self.me.clone();
            self.fading.start(TimerMode::SingleShot, Duration::from_millis(160), move || if let Some(v) = me.upgrade() { v.scene(true) });
            return;
        }
        let Some(d) = self.program.scene(&new.0, new.1, new.2, flip) else { return };
        let picture = Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(&d, new.1, new.2));
        self.scene.replace(Some(new));
        if old.is_none() || !same_size {
            if a.get_front() { a.set_scene1(picture) } else { a.set_scene0(picture) }
            return;
        }
        let front = !a.get_front();
        if front { a.set_scene1(picture) } else { a.set_scene0(picture) }
        a.set_front(front);
        // the one that cannot be seen any more is let go
        let me = self.me.clone();
        self.fading.start(TimerMode::SingleShot, Duration::from_millis(1100), move || if let Some(v) = me.upgrade() {
            let a = v.ui.global::<App>();
            if a.get_front() { a.set_scene0(Image::default()) } else { a.set_scene1(Image::default()) }
        });
    }

    /// Before the window goes: what was typed or clicked last is saved.
    pub fn closing(&self) {
        self.commit();
        self.flush();
    }

    pub fn size(&self) -> (f64, f64) {
        let s = self.ui.window().size().to_logical(self.ui.window().scale_factor());
        (s.width as f64, s.height as f64)
    }
}
