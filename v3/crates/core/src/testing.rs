//! A made-up game for tests: the screen is what the test paints, the clock only moves when the bot waits.
use crate::{config, device::Device, Bot, Config, Control, Img, Pt, Res, Vision};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};

type React = Box<dyn FnMut(&mut Scene, &str) + Send>;

/// What the test can change when the bot does something.
pub struct Scene {
    pub screen: Img,
    pub now: f64,
    /// everything the bot did: "tap 100 200", "swipe ...", "keyevent 4", "text abc", "pinch", "drag", "shell ..."
    pub done: Vec<String>,
    /// free for the test
    pub step: usize,
}

pub struct Fake {
    pub scene: Mutex<Scene>,
    react: Mutex<React>,
    watched: AtomicBool,
}

impl Fake {
    /// `react` is called after every tap, swipe or key, with the last entry of `done`.
    pub fn new(screen: Img, react: impl FnMut(&mut Scene, &str) + Send + 'static) -> Arc<Fake> {
        Arc::new(Fake { scene: Mutex::new(Scene { screen, now: 1_800_000_000.0, done: vec![], step: 0 }), react: Mutex::new(Box::new(react)), watched: AtomicBool::new(false) })
    }

    /// From now on `react` is also called with "look" before every look at the screen, so the game can go on by itself.
    pub fn watch(&self) {
        self.watched.store(true, SeqCst);
    }

    fn act(&self, what: String) {
        let mut s = self.scene.lock().unwrap();
        s.done.push(what.clone());
        (self.react.lock().unwrap())(&mut s, &what);
    }

    pub fn done(&self) -> Vec<String> {
        self.scene.lock().unwrap().done.clone()
    }

    /// Places tapped so far (with the bot's few pixels of scatter).
    pub fn taps(&self) -> Vec<Pt> {
        self.done().iter().filter_map(|d| tapped(d)).collect()
    }
}

/// The place of a "tap x y".
pub fn tapped(done: &str) -> Option<Pt> {
    let mut n = done.strip_prefix("tap ")?.split(' ').map(|v| v.parse().ok());
    Some((n.next()??, n.next()??))
}

pub fn near(a: Pt, b: Pt, by: i32) -> bool {
    (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by
}

impl Device for Fake {
    fn screenshot(&self) -> Res<Img> {
        let mut s = self.scene.lock().unwrap();
        s.now += 0.05;
        if self.watched.load(SeqCst) {
            (self.react.lock().unwrap())(&mut s, "look");
        }
        Ok(s.screen.clone())
    }

    fn input(&self, commands: &str) -> Res<()> {
        for c in commands.split(" ; ") {
            self.act(c.trim_start_matches("input ").to_string());
        }
        Ok(())
    }

    fn shell(&self, command: &str) -> String {
        self.act(format!("shell {command}"));
        if command.starts_with("pidof") { "1234".into() } else { String::new() }
    }

    fn pinch(&self, _: [Pt; 2], _: [Pt; 2], _: i32) -> bool {
        self.act("pinch".into());
        true
    }

    fn drag(&self, a: Pt, b: Pt, _: f64) -> bool {
        self.act(format!("drag {} {} {} {}", a.0, a.1, b.0, b.1));
        true
    }

    fn now(&self) -> f64 {
        self.scene.lock().unwrap().now
    }

    fn wait(&self, seconds: f64) {
        self.scene.lock().unwrap().now += seconds.max(0.001);
    }
}

/// The repository's runtime folder with a throw-away folder for settings and logs.
pub fn use_repo() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let app = std::env::var_os("CRB_APP_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../runtime"));
        let data = std::env::temp_dir().join(format!("crb-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data); // left by an older run with the same number
        std::fs::create_dir_all(data.join("profiles")).unwrap();
        crate::paths::set(&app, &data);
        std::env::set_var("CRB_ZOOM_NORMALIZE", "0");
    });
}

/// The templates are read once for all tests of a program.
pub fn vision() -> Arc<Vision> {
    static V: OnceLock<Arc<Vision>> = OnceLock::new();
    use_repo();
    V.get_or_init(|| Arc::new(Vision::new())).clone()
}

/// A running bot with the default settings and these changes.
pub fn bot(fake: Arc<Fake>, settings: &[(&str, serde_json::Value)]) -> Bot {
    use_repo();
    let mut cfg = Config::default();
    for (k, v) in config::catalogue()["defaults"].as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    for (k, v) in settings {
        cfg.set(k, v.clone());
    }
    let ctl = Arc::new(Control::default());
    ctl.start();
    Bot::new(fake, ctl, vision(), cfg)
}

/// A plain 1600x900 screen in one colour (blue, green, red).
pub fn plain(colour: [u8; 3]) -> Img {
    Img { w: 1600, h: 900, c: 3, d: colour.repeat(1600 * 900) }
}

/// Put a picture on the screen with its top left corner at (x, y); grey pictures become grey pixels.
pub fn paint(screen: &mut Img, picture: &Img, at: Pt) {
    for y in 0..picture.h as i32 {
        for x in 0..picture.w as i32 {
            let (sx, sy) = (at.0 + x, at.1 + y);
            if sx < 0 || sy < 0 || sx >= screen.w as i32 || sy >= screen.h as i32 {
                continue;
            }
            let p = picture.px(x as usize, y as usize);
            let i = (sy as usize * screen.w + sx as usize) * 3;
            screen.d[i..i + 3].copy_from_slice(&if picture.c == 1 { [p[0]; 3] } else { [p[0], p[1], p[2]] });
        }
    }
}

/// Paint a saved picture (by its key) with its middle at this place.
pub fn put(screen: &mut Img, key: &str, middle: Pt) {
    let t = vision().get(key).unwrap_or_else(|| panic!("no picture {key}"));
    // the bot keeps them in grey, the game draws in colour: the end of a battle is known by its green button too
    let colour = Img::load(&crate::paths::app(&format!("templates/{key}.png"))).filter(|c| (c.w, c.h) == (t.img.w, t.img.h));
    let img = colour.as_ref().unwrap_or(&t.img);
    paint(screen, img, (middle.0 - img.w as i32 / 2, middle.1 - img.h as i32 / 2));
}

/// A home village: its permanent buttons on grass.
pub fn home() -> Img {
    let mut s = plain([60, 160, 110]);
    for (key, at) in [("attack_button", (103, 796)), ("build_button", (1500, 800)), ("shop_button_home", (1510, 450))] {
        put(&mut s, key, at);
    }
    s
}
