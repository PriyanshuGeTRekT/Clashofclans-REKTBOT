//! The bot as every part of it sees it: the screen, taps, waiting, settings, statistics, the account being played.
use crate::{brain::{Brain, NoBrain}, config, device::Device, points, say, zoom, Area, Config, Control, Frame, Halt, Pt, Res, Stats, Vision, PACKAGE};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, RwLock};

type Kept = HashMap<(TypeId, Option<String>), Box<dyn Any + Send>>;

pub struct Bot {
    pub dev: Arc<dyn Device>,
    pub ctl: Arc<Control>,
    pub vision: Arc<Vision>,
    pub stats: Mutex<Stats>,
    cfg: RwLock<Arc<Config>>,
    account: Mutex<Option<String>>,
    timers: Mutex<HashMap<(String, Option<String>), f64>>,
    kept: Mutex<Kept>,
    popup_look: Mutex<f64>,
    /// called when a part of the bot changes a setting or the account
    pub changed: Mutex<Option<Box<dyn Fn(&Bot) + Send>>>,
    /// how often the game was started again
    pub restarts: AtomicU32,
    pub zoom: Mutex<zoom::Zoom>,
    brain: RwLock<Arc<dyn Brain>>,
    doing: Mutex<(String, Vec<String>)>,
    rest: Mutex<Option<(f64, String)>>,
    /// gets every screenshot the bot takes, for the picture in the window
    pub watcher: RwLock<Option<Box<dyn Fn(&Frame) + Send + Sync>>>,
}

impl Bot {
    pub fn new(dev: Arc<dyn Device>, ctl: Arc<Control>, vision: Arc<Vision>, cfg: Config) -> Bot {
        let now = dev.now();
        Bot {
            dev, ctl, vision, stats: Mutex::new(Stats::new(now)), cfg: RwLock::new(Arc::new(cfg.effective())), account: Default::default(),
            timers: Default::default(), kept: Default::default(), popup_look: Mutex::new(0.0), changed: Default::default(),
            restarts: AtomicU32::new(0), zoom: Default::default(), brain: RwLock::new(Arc::new(NoBrain)),
            doing: Default::default(), rest: Default::default(), watcher: Default::default(),
        }
    }

    pub fn brain(&self) -> Arc<dyn Brain> {
        self.brain.read().unwrap().clone()
    }

    pub fn set_brain(&self, brain: Arc<dyn Brain>) {
        *self.brain.write().unwrap() = brain;
    }

    // ---- settings and memory ----

    pub fn cfg(&self) -> Arc<Config> {
        self.cfg.read().unwrap().clone()
    }

    /// Use these settings from now on, with what the "only" modes leave out switched off.
    pub fn set_cfg(&self, cfg: Config) {
        *self.cfg.write().unwrap() = Arc::new(cfg.effective());
        self.tell_changed();
    }

    /// Keep a setting the bot found out by itself, for the account being played.
    pub fn save_setting(&self, key: &str, v: impl Into<serde_json::Value>) {
        let v = v.into();
        if let Err(e) = config::change(key, v.clone(), self.account().as_deref()) {
            say!("[CONFIG] {key} could not be saved: {e}");
        }
        let mut c = (*self.cfg()).clone();
        c.set(key, v);
        self.set_cfg(c);
    }

    /// Say in a few words what the bot is doing now; {0} stands for the first of `args`. Shown in the window.
    pub fn doing(&self, text: &str, args: &[&str]) {
        let new = (text.to_string(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        let mut d = self.doing.lock().unwrap();
        if *d != new {
            *d = new;
            drop(d);
            self.tell_changed();
        }
    }

    pub fn doing_now(&self) -> (String, Vec<String>) {
        self.doing.lock().unwrap().clone()
    }

    /// Close the game and leave it closed for a while. Stop and "Run recovery" end it early. The game has to be started
    /// again afterwards.
    pub fn rest(&self, seconds: f64, why: &str) -> Res<()> {
        let end = self.now() + seconds;
        let clock = chrono::Local::now() + chrono::Duration::milliseconds((seconds * 1000.0) as i64);
        say!("[SCHEDULE] {why}: closing Clash of Clans until {}", clock.format("%H:%M"));
        self.close_game();
        *self.rest.lock().unwrap() = Some((end, why.to_string()));
        self.tell_changed();
        let waited = loop {
            let left = end - self.now();
            if left <= 0.0 {
                break Ok(());
            }
            if let Err(e) = self.pause_point().and_then(|_| self.wait(left.min(5.0))) {
                break Err(e);
            }
        };
        *self.rest.lock().unwrap() = None;
        self.tell_changed();
        waited?;
        say!("[SCHEDULE] Resuming");
        Ok(())
    }

    /// Until when the bot rests, and why.
    pub fn resting(&self) -> Option<(f64, String)> {
        self.rest.lock().unwrap().clone()
    }

    fn tell_changed(&self) {
        if let Some(f) = &*self.changed.lock().unwrap() {
            f(self);
        }
    }

    pub fn account(&self) -> Option<String> {
        self.account.lock().unwrap().clone()
    }

    /// Play as this account from now on: its settings, its timers.
    pub fn set_account(&self, name: Option<&str>) {
        *self.account.lock().unwrap() = name.map(String::from);
        self.set_cfg(config::load(name));
    }

    /// Is the time up that `later` set? Every account has its own timers.
    pub fn due(&self, timer: &str) -> bool {
        self.now() >= self.next_time(timer)
    }

    pub fn next_time(&self, timer: &str) -> f64 {
        self.timers.lock().unwrap().get(&(timer.into(), self.account())).copied().unwrap_or(0.0)
    }

    /// The earliest time of all timers of this account whose name begins like this.
    pub fn next_like(&self, start: &str) -> Option<f64> {
        let me = self.account();
        self.timers.lock().unwrap().iter().filter(|((name, who), _)| *who == me && name.starts_with(start)).map(|(_, at)| *at).reduce(f64::min)
    }

    pub fn later(&self, timer: &str, seconds: f64) {
        let at = self.now() + seconds;
        self.timers.lock().unwrap().insert((timer.into(), self.account()), at);
    }

    /// Something a part of the bot remembers for as long as the bot runs, one value for all accounts.
    /// Don't call `kept` or `kept_own` again inside.
    pub fn kept<T: Default + Send + 'static, R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.keep(None, f)
    }

    /// The same with one value per account.
    pub fn kept_own<T: Default + Send + 'static, R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.keep(self.account().or(Some(String::new())), f)
    }

    fn keep<T: Default + Send + 'static, R>(&self, who: Option<String>, f: impl FnOnce(&mut T) -> R) -> R {
        let mut k = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let v = k.entry((TypeId::of::<T>(), who)).or_insert_with(|| Box::<T>::default());
        f(v.downcast_mut::<T>().expect("same type"))
    }

    pub fn stat<R>(&self, f: impl FnOnce(&mut Stats) -> R) -> R {
        f(&mut self.stats.lock().unwrap_or_else(|e| e.into_inner()))
    }

    // ---- time ----

    pub fn now(&self) -> f64 {
        self.dev.now()
    }

    /// Wait, but leave at once when Stop is pressed.
    pub fn wait(&self, seconds: f64) -> Res<()> {
        let end = self.now() + seconds;
        loop {
            self.ctl.check()?;
            let left = end - self.now();
            if left <= 0.0 {
                return Ok(());
            }
            self.dev.wait(left.min(0.25));
        }
    }

    pub fn wait_between(&self, a: f64, b: f64) -> Res<()> {
        self.wait(a + (b - a) * fastrand::f64())
    }

    /// A place where the bot can stay while it is paused or leaves the village to another device.
    pub fn pause_point(&self) -> Res<()> {
        self.only_pause()?;
        if self.ctl.hold() <= self.now() {
            return Ok(());
        }
        self.ctl.still.store(true, SeqCst);
        self.tell_changed();
        let over = loop {
            if self.ctl.hold() <= self.now() {
                break Ok(());
            }
            if let Err(e) = self.wait(0.5) {
                break Err(e);
            }
        };
        self.ctl.still.store(false, SeqCst);
        self.tell_changed();
        over
    }

    /// The same in a battle and while a base is offered. The clock of the game goes on there, so a break has to wait:
    /// the bot stood still in the middle of a battle and its loot was not counted.
    pub fn only_pause(&self) -> Res<()> {
        self.ctl.check()?;
        if self.ctl.is_paused() {
            let now = self.now();
            self.stat(|s| s.pause(now));
            while self.ctl.is_paused() {
                self.wait(0.2)?;
            }
            let now = self.now();
            self.stat(|s| s.resume(now));
        }
        Ok(())
    }

    // ---- screen ----

    /// A new screenshot. Error windows of the game are dealt with here, wherever the bot is.
    pub fn grab(&self) -> Res<Frame> {
        self.ctl.check()?;
        let f = self.grab_plain()?;
        let now = self.now();
        let look = {
            let mut t = self.popup_look.lock().unwrap();
            let due = now - *t >= 4.0;
            if due {
                *t = now;
            }
            due
        };
        if look && crate::recovery::handle_error_window(self, &f)? {
            return self.grab_plain();
        }
        Ok(f)
    }

    /// A screenshot without the look for error windows.
    pub fn grab_plain(&self) -> Res<Frame> {
        self.ctl.check()?;
        let f = Frame::new(self.dev.screenshot()?);
        if let Some(w) = &*self.watcher.read().unwrap() {
            w(&f);
        }
        Ok(f)
    }

    /// Look for a picture on a new screenshot.
    pub fn find(&self, key: &str, threshold: f32, area: impl Into<Option<Area>>) -> Res<Option<Pt>> {
        Ok(self.vision.find(&self.grab()?, key, threshold, area))
    }

    /// Look again and again until it is there or the time is up.
    pub fn wait_for(&self, key: &str, threshold: f32, area: impl Into<Option<Area>>, seconds: f64, every: f64) -> Res<Option<Pt>> {
        let area = area.into();
        self.wait_until(seconds, every, |b, f| Ok(b.vision.find(f, key, threshold, area)))
    }

    pub fn wait_until<T>(&self, seconds: f64, every: f64, mut look: impl FnMut(&Bot, &Frame) -> Res<Option<T>>) -> Res<Option<T>> {
        let end = self.now() + seconds;
        // short steps are there because something moves: those stay
        let every = if every >= 0.5 && self.ctl.saver.load(SeqCst) { every * 1.6 } else { every };
        loop {
            if let Some(v) = look(self, &self.grab()?)? {
                return Ok(Some(v));
            }
            if self.now() >= end {
                return Ok(None);
            }
            self.wait(every)?;
        }
    }

    pub fn is_home(&self) -> Res<bool> {
        Ok(self.vision.is_home(&self.grab()?))
    }

    /// Keep a picture in the logs folder. It may show names, so it leaves this computer only when the person ticks it in a report.
    pub fn save_picture(&self, f: &Frame, name: &str) {
        let path = crate::paths::log_picture(name);
        match std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| f.save(&path)) {
            Ok(()) => say!("[LOG] Screen saved to logs/{}", path.file_name().unwrap_or_default().to_string_lossy()),
            Err(e) => say!("[LOG] The screen could not be saved: {e}"),
        }
    }

    // ---- fingers ----

    fn tap_near(&self, at: Pt, dx: i32, dy: i32) -> Res<()> {
        self.ctl.check()?;
        self.dev.input(&format!("input tap {} {}", at.0 + fastrand::i32(-dx..=dx), at.1 + fastrand::i32(-dy..=dy)))
    }

    /// Tap a button, a few pixels off like a finger.
    pub fn tap(&self, at: Pt) -> Res<()> {
        self.tap_near(at, 5, 2)
    }

    pub fn tap_small(&self, at: Pt) -> Res<()> {
        self.tap_near(at, 2, 2)
    }

    pub fn tap_exact(&self, at: Pt) -> Res<()> {
        self.tap_near(at, 0, 0)
    }

    pub fn tap_in(&self, a: Area) -> Res<()> {
        self.tap_exact((fastrand::i32(a.0..=a.2), fastrand::i32(a.1..=a.3)))
    }

    /// Several taps in one go, for troops.
    pub fn tap_many(&self, at: &[Pt]) -> Res<()> {
        if at.is_empty() {
            return Ok(());
        }
        let j = || fastrand::i32(-2..=2);
        self.dev.input(&at.iter().map(|p| format!("input tap {} {}", p.0 + j(), p.1 + j())).collect::<Vec<_>>().join(" ; "))
    }

    /// (x1, y1, x2, y2, milliseconds)
    pub fn swipe(&self, s: (i32, i32, i32, i32, i32)) -> Res<()> {
        self.dev.input(&format!("input swipe {} {} {} {} {}", s.0, s.1, s.2, s.3, s.4))
    }

    /// Hold a finger on a place.
    pub fn hold(&self, at: Pt, ms: i32) -> Res<()> {
        self.swipe((at.0, at.1, at.0, at.1, ms))
    }

    pub fn back(&self) -> Res<()> {
        self.dev.input("input keyevent 4")
    }

    /// Type a text into the field that has the cursor (letters, digits, spaces).
    pub fn type_text(&self, text: &str) -> Res<()> {
        let safe: String = text.chars().map(|c| if c == ' ' { 's' } else { c }).filter(|c| c.is_ascii_alphanumeric()).collect();
        if text.chars().all(|c| c.is_ascii_alphanumeric()) {
            return self.dev.input(&format!("input text {safe}"));
        }
        let words: Vec<String> = text.split(' ').map(|w| w.chars().filter(char::is_ascii_alphanumeric).collect::<String>()).filter(|w| !w.is_empty()).collect();
        self.dev.input(&format!("input text {}", words.join("%s")))
    }

    // ---- the game ----

    pub fn game_running(&self) -> bool {
        !self.dev.shell(&format!("pidof {PACKAGE}")).trim().is_empty()
    }

    pub fn game_in_front(&self) -> bool {
        ["dumpsys window windows", "dumpsys window"].iter().find_map(|c| {
            let out = self.dev.shell(c);
            let focus: Vec<&str> = out.lines().filter(|l| l.contains("mCurrentFocus") || l.contains("mFocusedApp")).collect();
            (!focus.is_empty()).then(|| focus.iter().any(|l| l.contains(PACKAGE)))
        }).unwrap_or(false)
    }

    /// adb answers before Android has finished starting, and a game opened then does not stay open.
    pub fn wait_for_android(&self, seconds: f64) -> Res<()> {
        let end = self.now() + seconds;
        while self.now() < end && self.dev.shell("getprop sys.boot_completed").trim() != "1" {
            self.wait(1.0)?;
        }
        Ok(())
    }

    pub fn start_game(&self) {
        say!("[ADB] Launching Clash of Clans");
        self.dev.shell(&format!("monkey -p {PACKAGE} -c android.intent.category.LAUNCHER 1"));
        self.restarts.fetch_add(1, SeqCst);
    }

    pub fn close_game(&self) {
        say!("[ADB] Closing Clash of Clans");
        self.dev.shell(&format!("am force-stop {PACKAGE}"));
    }

    /// The Android display the game is on, None when that can't be told. The bot only sees display 0.
    pub fn game_display(&self) -> Option<u32> {
        let mut display = None;
        for l in self.dev.shell("dumpsys window displays").lines() {
            if let Some((_, rest)) = l.split_once("mDisplayId=") {
                display = rest.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).or(display);
            } else if l.contains("mCurrentFocus=") && l.contains(PACKAGE) {
                return display;
            }
        }
        None
    }

    /// Switch Android to 1600x900 at 300 DPI when it draws at another size. True when it was changed.
    pub fn fix_screen_size(&self) -> Res<bool> {
        let read = || {
            let last = |s: String| s.lines().rev().find_map(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()));
            let size = last(self.dev.shell("wm size")).and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some((w.trim().parse::<i32>().ok()?, h.trim().parse::<i32>().ok()?))
            });
            (size, last(self.dev.shell("wm density")).and_then(|d| d.parse::<i32>().ok()))
        };
        let good = |(w, h): (i32, i32)| (w.max(h), w.min(h)) == (1600, 900);
        let (Some(size), dpi) = read() else { return Ok(false) };
        if good(size) && dpi.is_none_or(|d| d == 300) {
            return Ok(false);
        }
        say!("[ADB] The emulator screen is {}x{} at {} DPI; the bot needs 1600x900 at 300 DPI. Switching Android to that \
              (the emulator window keeps its size).", size.0, size.1, dpi.unwrap_or(0));
        self.dev.shell(&format!("wm size {} ; wm density 300", if size.0 >= size.1 { "1600x900" } else { "900x1600" }));
        self.wait(2.0)?;
        let (now, dpi) = read();
        if !now.is_some_and(good) || dpi.is_some_and(|d| d != 300) {
            return Err(Halt::Failed("The emulator did not accept the screen size. Set 1600x900 at 300 DPI in its settings, \
                restart it, then press Start again.".into()));
        }
        if self.game_running() {
            say!("[ADB] Restarting Clash of Clans so it uses the new screen size");
            self.close_game();
            self.wait(1.0)?;
        }
        Ok(true)
    }

    /// Tap an empty place, which closes most small windows.
    pub fn tap_away(&self) -> Res<()> {
        self.tap(points::SAFE_CLOSE_POINT)
    }
}
