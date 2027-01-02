//! A made-up program behind the window, and a screen that only exists in memory.
use core3::Img;
use serde_json::{json, Map, Value};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel, SharedString};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use window::{slint, Picture, Program, View};

pub struct Fake {
    /// (id, question, what was sent)
    pub asked: RefCell<Vec<(u64, String, Value)>>,
    pub log: RefCell<Vec<(String, Value)>>,
    pub values: RefCell<Map<String, Value>>,
}

fn v3() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn app_dir() -> PathBuf {
    std::env::var_os("CRB_APP_DIR").map(PathBuf::from).unwrap_or_else(|| v3().join("../runtime"))
}

fn read(path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(v3().join(path)).unwrap()).unwrap()
}

pub fn words(lang: &str) -> Value {
    if lang == "en" { json!({}) } else { read(&format!("lang/{lang}.json")) }
}

impl Program for Fake {
    fn ask(&self, id: u64, what: &str, body: Value) {
        self.log.borrow_mut().push((what.into(), body.clone()));
        self.asked.borrow_mut().push((id, what.into(), body));
    }

    fn picture(&self, path: &str) -> Option<Picture> {
        if path.starts_with("report/") {
            return self.live();
        }
        let i = Img::decode_with_alpha(&std::fs::read(app_dir().join(path)).ok()?)?;
        let rgba = i.d.chunks_exact(i.c).flat_map(|p| [p[2], p[1], p[0], if i.c == 4 { p[3] } else { 255 }]).collect();
        Some((rgba, i.w as u32, i.h as u32))
    }

    fn scene(&self, name: &str, w: u32, h: u32, flip: bool) -> Option<Vec<u8>> {
        let whole = Img::load(&app_dir().join(format!("assets/scenes/{name}.jpg")))?;
        Some(imgproc::cover(&whole, w as usize, h as usize, 0.62, flip).rgb_bytes())
    }

    fn live(&self) -> Option<Picture> {
        // a made-up picture: a green field with a grid
        let (w, h) = (800, 450);
        Some(((0..w * h).flat_map(|i| if (i % w) % 50 < 2 || (i / w) % 50 < 2 { [60, 110, 50, 255] } else { [86, 150, 70, 255] }).collect(), w, h))
    }
}

impl Fake {
    fn answer(&self, what: &str, body: &Value) -> Result<Value, String> {
        Ok(match what {
            "set" => {
                self.values.borrow_mut().extend(body["values"].as_object().unwrap().clone());
                json!({ "values": *self.values.borrow(), "own": [] })
            }
            "values" => json!({ "values": *self.values.borrow(), "own": if body["account"].is_string() { json!(["ATTACK_MIN_GOLD"]) } else { json!([]) } }),
            "words" => words(body["language"].as_str().unwrap()),
            "check" => json!([{ "name": "Emulator", "ok": true, "text": "MEmu answers." }, { "name": "Clash of Clans", "ok": true, "text": "Installed and open." },
                { "name": "Screen size", "ok": false, "text": "It is 1280 x 720. The bot needs 1600 x 900.", "fix": "size" }, { "name": "Game language", "ok": true, "text": "English." }]),
            "find" => json!([{ "name": "MEmu", "address": "127.0.0.1:21503", "host": "127.0.0.1", "port": 21503, "kind": "memu" }]),
            "list" => {
                let heroes: Vec<Value> = [("Barbarian King", "king"), ("Archer Queen", "queen"), ("Grand Warden", "warden")].iter().map(|(n, p)| json!({ "name": n, "pic": format!("templates/tabs/hero_{p}.png") })).collect();
                let names = ["Cannon", "Archer Tower", "Mortar", "X-Bow", "Eagle Artillery"];
                let defenses: Vec<Value> = (0..26).map(|i| names.get(i).map_or(format!("Tower {i}"), |n| n.to_string())).map(|n| json!({ "name": n })).collect();
                json!({ "free": true, "groups": [["Heroes", heroes], ["Defenses", defenses]] })
            }
            "report" if body["do"] == "look" => json!({ "pictures": [{ "id": "1", "name": "now" }, { "id": "2", "name": "trader_not_found_2027-01-01_20-41-54" }, { "id": "3", "name": "search_stuck_2027-01-01_20-43-33" }] }),
            "report" if body["do"] == "send" && body["title"] == "No net" => return Err("The report could not be sent. Try again later, or write to us on Discord.".into()),
            "report" => json!({ "number": 12 }),
            "files" => json!([{ "id": "9", "name": "" }]),
            "goal" => json!({ "changes": [{ "key": "ATTACK_MIN_DARK", "value": 5000 }, { "key": "END_CONDITIONS_ENABLED", "value": true }, { "key": "END_AFTER_HOURS", "value": 3 }] }),
            "start" => return Err("The emulator does not answer".into()),
            _ => Value::Null,
        })
    }
}

struct Memory(Rc<MinimalSoftwareWindow>);

thread_local!(pub static CLIPBOARD: RefCell<String> = Default::default());

impl Platform for Memory {
    fn set_clipboard_text(&self, text: &str, _: slint::platform::Clipboard) {
        CLIPBOARD.with(|c| *c.borrow_mut() = text.into());
    }

    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> std::time::Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed()
    }
}

pub struct Test {
    pub v: Rc<View>,
    pub p: Rc<Fake>,
    pub w: Rc<MinimalSoftwareWindow>,
}

pub struct Look<'a> {
    pub lang: &'a str,
    pub theme: &'a str,
    pub scale: f64,
    pub phase: &'a str,
    pub advanced: bool,
    pub welcome: bool,
    pub accounts: bool,
    pub size: (u32, u32),
    /// pictures for the README: sharp, with the drawn village instead of the game
    pub guide: bool,
}

impl Default for Look<'_> {
    fn default() -> Self {
        Look { lang: "en", theme: "dark", scale: 1.0, phase: "stopped", advanced: false, welcome: false, accounts: false, size: (1180, 840), guide: false }
    }
}

pub fn hello(l: &Look) -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let on = !matches!(l.phase, "stopped" | "problem");
    let b = |stars: i32, won: [i64; 3], th: i32, min: f64, kind: &str| json!({ "stars": stars, "won": won, "townhall": th, "at": now - min * 60.0, "kind": kind });
    let accounts = if l.accounts { json!([{ "name": "Main", "enabled": true, "own": 0 }, { "name": "Second", "enabled": true, "own": 4 }, { "name": "Mini", "enabled": false, "own": 0 }]) } else { json!([]) };
    let battles = if on { json!([b(2, [812300, 790100, 6120], 16, 2.0, "farm"), b(1, [540200, 611900, 3900], 15, 6.0, "farm"), b(3, [1204500, 1180300, 9400], 14, 11.0, "ranked"),
        b(1, [498000, 520700, 2100], 15, 15.0, "farm"), b(0, [120500, 98000, 400], 17, 20.0, "war"), b(2, [903100, 870000, 7300], 16, 24.0, "farm"), b(3, [1010400, 955200, 8100], 15, 31.0, "farm"),
        b(1, [455000, 610300, 2900], 15, 37.0, "farm"), b(2, [760800, 702100, 5200], 16, 43.0, "farm"), b(2, [690300, 812400, 4700], 14, 50.0, "farm"), b(3, [1120000, 990500, 8800], 16, 57.0, "farm"), b(0, [88000, 140200, 0], 17, 63.0, "farm"),
        b(2, [840200, 793000, 6600], 15, 70.0, "farm"), b(1, [520100, 433800, 3100], 16, 77.0, "farm"), b(2, [903100, 870000, 7300], 16, 84.0, "farm"), b(3, [980500, 1043000, 9100], 15, 92.0, "farm")]) } else { json!([]) };
    let stats = if on { json!({ "started": now - 7480.0, "paused_since": null, "paused_total": 0, "attacks": 38, "gold": 21840300, "elixir": 23110850, "dark": 201400, "stars": [2, 21, 11, 4],
        "townhalls": { "15": 14, "16": 9, "14": 8 }, "walls": 11, "troops_donated": 24, "spells_donated": 3, "requests_answered": 6, "builder": { "attacks": 3 } }) }
        else { json!({ "started": now, "paused_since": null, "paused_total": 0, "attacks": 0, "gold": 0, "elixir": 0, "dark": 0, "stars": [0, 0, 0, 0], "townhalls": {}, "walls": 0, "builder": { "attacks": 0 } }) };
    let lines = ["[SEARCH]G:812300 E:790100 D:6120", "[SEARCH]Loot good. Attacking", "[BATTLE] Result: 2 star(s), loot 812300/790100/6120 (edragon)", "[HOME]Home Village confirmed",
        "[ARMY]Edit Army button not found, and this line is long enough to need a second row on the screen, because it says much more than anybody wants to read in a log of a program that plays a game all day long"];
    let languages: Vec<Value> = std::iter::once(json!(["en", "English"])).chain([("ar", "العربية"), ("de", "Deutsch"), ("fa", "فارسی"), ("hi", "हिन्दी"), ("ja", "日本語"), ("ko", "한국어"), ("ru", "Русский"), ("th", "ไทย"), ("tw", "繁體中文"), ("vi", "Tiếng Việt"), ("zh", "简体中文")].map(|(a, b)| json!([a, b]))).collect();
    json!({
        "state": {
            "version": "3.0.0", "phase": l.phase, "doing": { "text": "Attacking a base", "args": [] }, "until": now + 900.0, "turn": now + 1500.0, "account": if l.accounts { json!("Main") } else { Value::Null }, "frame": (on && !l.guide) as i32,
            "next": { "collect": now + 260.0, "buildings": now + 1100.0, "builderbase": now + 2900.0, "donate": now + 20.0 }, "builders": [], "clangames": null, "stats": stats, "battles": battles,
            "problem": if l.phase == "problem" { json!({ "text": "The emulator does not answer", "args": [], "help": "Open it, wait until Android has started and press Start again." }) } else { Value::Null },
            "question": null, "accounts": accounts, "scripts": ["PHMOD-DragLoon"], "update": if l.advanced { json!({ "version": "3.0.1" }) } else { json!({ "checked": true }) }, "community": true, "languages": languages, "web": "http://192.168.1.20:8787/",
            "prefs": { "theme": l.theme, "advanced": l.advanced, "scale": l.scale, "language": l.lang, "tray": true, "autostart": false, "saver": false, "welcomed": !l.welcome }, "checks": [],
        },
        "catalogue": read("crates/core/data/settings.json"), "jobs": read("ui/jobs.json"), "words": words(l.lang), "now": now, "updates": { "daily": true, "undo": "2.1.37" }, "welcome": l.welcome,
        "log": (0..60).map(|i| format!("12:{:02}:{:02} {}", i / 6, i * 10 % 60, lines[i % 5])).collect::<Vec<_>>(),
        "values": { "MULTI_VILLAGE_ENABLED": l.accounts, "COLLECT_RESOURCES": true, "AUTO_UPGRADE_BUILDINGS": true, "DONATE_ENABLED": true, "BB_ATTACKS_ENABLED": true, "ATTACK_MIN_GOLD": 400000, "ATTACK_MIN_ELIXIR": 400000, "SCHED_BREAKS_ENABLED": true, "SELECTED_ATTACK_STRATEGY": "edragon" }, "own": [],
    })
}

/// One window for each thread: a test opens one.
pub fn open(l: &Look) -> Test {
    thread_local!(static W: Rc<MinimalSoftwareWindow> = {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Memory(w.clone()))).unwrap();
        window::fonts(window::FONTS.iter().filter_map(|f| std::fs::read(app_dir().join("assets").join(f)).ok()));
        w
    });
    let w = W.with(|w| w.clone());
    w.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: if l.guide { 1.5 } else { 1.0 } });
    w.set_size(PhysicalSize::new(l.size.0, l.size.1));
    let h = hello(l);
    let p = Rc::new(Fake { asked: Default::default(), log: Default::default(), values: RefCell::new(h["values"].as_object().unwrap().clone()) });
    let v = View::new(p.clone(), h).unwrap();
    slint::ComponentHandle::show(&v.ui).unwrap();
    v.begin();
    let t = Test { v, p, w };
    t.settle();
    t
}

impl Test {
    /// Answer what was asked and let the window follow.
    pub fn settle(&self) {
        for _ in 0..4 {
            slint::platform::update_timers_and_animations();
            for (id, what, body) in std::mem::take(&mut *self.p.asked.borrow_mut()) {
                self.v.answer(id, self.p.answer(&what, &body));
            }
        }
    }

    pub fn wait(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        self.settle();
    }

    pub fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        for e in [WindowEvent::PointerMoved { position }, WindowEvent::PointerPressed { position, button: PointerEventButton::Left }, WindowEvent::PointerReleased { position, button: PointerEventButton::Left }] {
            self.w.window().dispatch_event(e);
        }
        self.settle();
    }

    pub fn key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.w.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.w.window().dispatch_event(WindowEvent::KeyReleased { text });
        self.settle();
    }

    pub fn ctrl(&self, text: &str) {
        let c: SharedString = Key::Control.into();
        self.w.window().dispatch_event(WindowEvent::KeyPressed { text: c.clone() });
        self.key(text);
        self.w.window().dispatch_event(WindowEvent::KeyReleased { text: c });
    }

    /// What a button does.
    pub fn act(&self, what: &str, arg: &str) {
        slint::ComponentHandle::global::<window::made::App>(&self.v.ui).invoke_act(what.into(), arg.into());
        self.settle();
    }

    pub fn write(&self, text: &str) {
        text.chars().for_each(|c| self.key(c));
    }

    /// The window as a picture.
    pub fn picture(&self) -> Img {
        let s = self.w.size();
        let mut dots = vec![Rgb8Pixel::default(); (s.width * s.height) as usize];
        self.w.request_redraw();
        self.w.draw_if_needed(|r| {
            r.render(&mut dots, s.width as usize);
        });
        let mut i = Img::new(s.width as usize, s.height as usize, 3);
        i.d = dots.iter().flat_map(|p| [p.b, p.g, p.r]).collect();
        i
    }

    /// Kept when CRB_PICTURES names a folder.
    pub fn save(&self, name: &str) {
        let i = self.picture();
        if let Some(d) = std::env::var_os("CRB_PICTURES") {
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(PathBuf::from(d).join(format!("{name}.png")), i.png()).unwrap();
        }
    }
}
