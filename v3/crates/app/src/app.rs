//! What the window, the web page and the bot share. Whoever listens is told what changed; nobody has to ask again and again.
use crate::prefs::Prefs;
use core3::{config, log, paths, say, Battle, Bot, Control, Frame, Img, Res, Vision};
use imgproc::{resize, Interp};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Stopped,
    Starting,
    Running,
    Stopping,
    Problem,
}

/// What went wrong, in words the user can do something with.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub text: String,
    pub args: Vec<String>,
    pub help: String,
}

type Send_ = Box<dyn Fn(&str) + Send + Sync>;

struct Listener {
    id: u64,
    send: Send_,
    /// shown on a screen now: a hidden page gets nothing and catches up later
    awake: bool,
    live: bool,
    /// number of the last log line it got
    line: u64,
}

pub struct Inner {
    pub phase: Phase,
    pub bot: Option<Arc<Bot>>,
    pub battles: Vec<Value>,
    pub problem: Option<Problem>,
    pub checks: Value,
    pub update: Value,
    pub thread: Option<std::thread::JoinHandle<()>>,
    /// the last session, shown until the next start
    pub last: Map<String, Value>,
}

pub struct App {
    pub ctl: Arc<Control>,
    pub prefs: Prefs,
    pub inner: Mutex<Inner>,
    pub quitting: AtomicBool,
    listeners: Mutex<Vec<Listener>>,
    ids: AtomicU64,
    wake: SyncSender<()>,
    pictures: Mutex<Option<Arc<Vision>>>,
    live: Mutex<(u64, Option<Img>, Option<Instant>)>,
    live_wanted: AtomicBool,
    pub web_address: Mutex<Option<String>>,
    /// what the bot wants to know before it goes on, and the answer
    question: Mutex<(Option<(String, Vec<String>)>, Option<bool>)>,
    web: Mutex<Option<crate::web::Server>>,
    pub proxy: Mutex<Option<crate::window::Door>>,
    /// without a window the page is always there
    pub headless: AtomicBool,
    pub farm: host::farm::Farm,
    remote: OnceLock<Arc<smart::remote::Remote>>,
    community: OnceLock<Arc<smart::community::Community>>,
    website: OnceLock<Arc<smart::cloud::Cloud>>,
    /// somebody looks at the picture of the game on the website
    website_live: AtomicBool,
    /// pictures that can go along with a report
    pub report: Mutex<Vec<crate::report::Shot>>,
    /// the next screen in full size, for a report
    whole_wanted: AtomicBool,
    whole: Mutex<Option<Img>>,
}

/// Pictures of the screen for the window: at most one in this time.
const LIVE_EVERY: Duration = Duration::from_millis(1500);
/// a picture older than this is not sent to the website any more
const LIVE_OLD: Duration = Duration::from_secs(20);
const BATTLES: usize = 500;

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn new() -> Arc<App> {
        // one wake-up waiting is enough: the teller looks at everything
        let (wake, woken) = sync_channel(1);
        let app = Arc::new(App {
            ctl: Default::default(),
            prefs: Prefs::load(),
            inner: Mutex::new(Inner {
                phase: Phase::Stopped, bot: None, battles: vec![], problem: None, checks: json!([]), update: Value::Null, thread: None,
                last: Map::new(),
            }),
            quitting: AtomicBool::new(false),
            listeners: Default::default(),
            ids: AtomicU64::new(1),
            wake,
            pictures: Default::default(),
            live: Mutex::new((0, None, None)),
            live_wanted: AtomicBool::new(false),
            web_address: Default::default(),
            question: Default::default(),
            web: Default::default(),
            proxy: Default::default(),
            headless: AtomicBool::new(false),
            farm: Default::default(),
            remote: OnceLock::new(),
            community: OnceLock::new(),
            website: OnceLock::new(),
            website_live: AtomicBool::new(false),
            report: Default::default(),
            whole_wanted: AtomicBool::new(false),
            whole: Default::default(),
        });
        let teller = app.clone();
        std::thread::Builder::new().name("teller".into()).spawn(move || teller.tell_changes(woken)).expect("thread");
        let weak = Arc::downgrade(&app);
        log::listen(move |_| {
            if let Some(a) = weak.upgrade() {
                a.changed();
            }
        });
        let _ = app.remote.set(smart::remote::Remote::new(Arc::new(Phone(Arc::downgrade(&app)))));
        let weak = Arc::downgrade(&app);
        let _ = app.community.set(smart::community::Community::new(env!("CARGO_PKG_VERSION"), move || {
            use smart::community::State::*;
            match weak.upgrade() {
                Some(a) if a.phase() == Phase::Running => if a.ctl.is_paused() { Paused } else { Running },
                _ => Idle,
            }
        }));
        let desk = Arc::new(crate::panel::Website(Arc::downgrade(&app)));
        let _ = app.website.set(smart::cloud::Cloud::new(desk, env!("CARGO_PKG_VERSION"), host::farm::own_name().as_deref()));
        app
    }

    pub fn remote(&self) -> Arc<smart::remote::Remote> {
        self.remote.get().expect("set in new").clone()
    }

    pub fn community(&self) -> Arc<smart::community::Community> {
        self.community.get().expect("set in new").clone()
    }

    pub fn website(&self) -> Arc<smart::cloud::Cloud> {
        self.website.get().expect("set in new").clone()
    }

    /// On unless the user turned it off. Test copies set CRB_NO_COMMUNITY, so that they are not counted.
    fn sharing(&self) -> bool {
        self.community().enabled() && std::env::var_os("CRB_NO_COMMUNITY").is_none()
    }

    /// The web page, the messages and the statistics follow the settings.
    pub fn settings_changed(self: &Arc<Self>) {
        self.ctl.saver.store(self.prefs.on("saver"), SeqCst);
        let c = config::load(None);
        crate::web::apply(self, &c, self.headless.load(SeqCst), &mut lock(&self.web));
        self.remote().apply(&c);
        if self.sharing() {
            self.community().start();
        }
        self.website().start();
    }

    pub fn start_farm(self: &Arc<Self>) {
        let c = config::load(None);
        if host::farm::is_extra() || c.text("SMART_FARM_INSTANCES").trim().is_empty() {
            return;
        }
        let me = self.clone();
        let _ = std::thread::Builder::new().name("extra bots".into()).spawn(move || {
            me.farm.launch(&c, c.on("SMART_FARM_HEADLESS"), true);
            me.changed();
        });
    }

    pub fn stop_farm(self: &Arc<Self>) {
        if !host::farm::is_extra() && !host::farm::running().is_empty() {
            let me = self.clone();
            let _ = std::thread::Builder::new().name("extra bots".into()).spawn(move || me.farm.stop_all());
        }
    }

    pub fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    /// The pictures the bot compares with; loaded at the first start and kept.
    pub fn vision(&self) -> Arc<Vision> {
        lock(&self.pictures).get_or_insert_with(|| Arc::new(Vision::new())).clone()
    }

    pub fn bot(&self) -> Option<Arc<Bot>> {
        self.inner().bot.clone()
    }

    pub fn phase(&self) -> Phase {
        self.inner().phase
    }

    pub fn active(&self) -> bool {
        matches!(self.phase(), Phase::Starting | Phase::Running | Phase::Stopping)
    }

    pub fn set_phase(&self, phase: Phase) {
        self.inner().phase = phase;
        self.changed();
    }

    pub fn problem(&self, text: &str, args: &[&str], help: &str) {
        let mut i = self.inner();
        i.phase = Phase::Problem;
        i.problem = Some(Problem { text: text.into(), args: args.iter().map(|a| a.to_string()).collect(), help: help.into() });
        drop(i);
        self.changed();
    }

    /// Ask in the window and wait. False: go on without it, also when nobody answers for ten minutes.
    pub fn ask(&self, text: &str, args: &[String]) -> Res<bool> {
        say!("[QUESTION] {}", args.iter().enumerate().fold(text.to_string(), |t, (i, a)| t.replace(&format!("{{{i}}}"), a)));
        *lock(&self.question) = (Some((text.into(), args.to_vec())), None);
        self.changed();
        let end = host::sys::now() + 600.0;
        let answer = loop {
            if let Err(e) = self.ctl.check() {
                *lock(&self.question) = (None, None);
                self.changed();
                return Err(e);
            }
            if let Some(yes) = lock(&self.question).1 {
                break yes;
            }
            if host::sys::now() > end {
                break false;
            }
            host::sys::nap(0.3);
        };
        *lock(&self.question) = (None, None);
        self.changed();
        Ok(answer)
    }

    pub fn answer(&self, yes: bool) {
        lock(&self.question).1 = Some(yes);
    }

    pub fn battle(&self, battle: &Battle, account: Option<String>, now: f64) {
        let mut i = self.inner();
        i.battles.insert(0, json!({
            "stars": battle.stars, "won": battle.won, "at": now, "kind": battle.kind, "account": account,
            "townhall": battle.townhall.as_deref().and_then(|t| t.trim_start_matches("th").parse::<u32>().ok()),
        }));
        i.battles.truncate(BATTLES);
        drop(i);
        self.changed();
    }

    // ---- telling ----

    /// Something may look different now.
    pub fn changed(&self) {
        let _ = self.wake.try_send(());
    }

    pub fn listen(&self, send: impl Fn(&str) + Send + Sync + 'static) -> u64 {
        let id = self.ids.fetch_add(1, SeqCst);
        lock(&self.listeners).push(Listener { id, send: Box::new(send), awake: true, live: false, line: log::count() });
        id
    }

    pub fn forget(&self, id: u64) {
        lock(&self.listeners).retain(|l| l.id != id);
        self.count_live();
    }

    /// A page says whether it can be seen, and whether it shows the picture of the game.
    pub fn visible(&self, id: u64, awake: bool, live: bool) {
        let state = self.state();
        let mut all = lock(&self.listeners);
        if let Some(l) = all.iter_mut().find(|l| l.id == id) {
            if awake && !l.awake {
                (l.send)(&json!(["state", state]).to_string());
            }
            l.awake = awake;
            l.live = awake && live;
        }
        drop(all);
        self.count_live();
        self.changed();
    }

    fn count_live(&self) {
        let any = lock(&self.listeners).iter().any(|l| l.live) || self.website_live.load(SeqCst);
        self.live_wanted.store(any, SeqCst);
    }

    pub fn website_looks(&self, on: bool) {
        if self.website_live.swap(on, SeqCst) != on {
            self.count_live();
        }
    }

    pub fn tell(&self, kind: &str, value: &Value) {
        let text = json!([kind, value]).to_string();
        lock(&self.listeners).iter().filter(|l| l.awake).for_each(|l| (l.send)(&text));
    }

    fn tell_changes(&self, woken: Receiver<()>) {
        let mut before = Map::new();
        while woken.recv().is_ok() {
            // several changes in a row become one message
            std::thread::sleep(Duration::from_millis(150));
            let _ = woken.try_recv();
            if let Some(p) = &*lock(&self.proxy) {
                p(crate::window::Ask::Changed);
            }
            if !lock(&self.listeners).iter().any(|l| l.awake) {
                before.clear();
                continue;
            }
            let Value::Object(now) = self.state() else { continue };
            let new: Map<String, Value> = now.iter().filter(|(k, v)| before.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect();
            if !new.is_empty() {
                self.tell("state", &Value::Object(new));
            }
            before = now;
            for l in lock(&self.listeners).iter_mut().filter(|l| l.awake) {
                let (lines, count) = log::since(l.line);
                l.line = count;
                lines.iter().for_each(|line| (l.send)(&json!(["log", line]).to_string()));
            }
        }
    }

    // ---- the picture of the game ----

    /// Called with every screenshot of the bot.
    pub fn saw(&self, f: &Frame) {
        if self.whole_wanted.swap(false, SeqCst) {
            *lock(&self.whole) = Some(f.img.clone());
        }
        if !self.live_wanted.load(SeqCst) {
            return;
        }
        let mut live = lock(&self.live);
        if live.2.is_some_and(|t| t.elapsed() < if self.ctl.saver.load(SeqCst) { LIVE_EVERY * 4 } else { LIVE_EVERY }) {
            return;
        }
        *live = (live.0 + 1, Some(resize(&f.img, f.img.w / 2, f.img.h / 2, Interp::Area)), Some(Instant::now()));
        let n = live.0;
        drop(live);
        self.tell("frame", &n.into());
    }

    /// The screen of the game as the bot sees it in the next seconds. None while it does not play.
    pub fn picture_now(&self) -> Option<Img> {
        if !self.active() {
            return None;
        }
        self.whole_wanted.store(true, SeqCst);
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(i) = lock(&self.whole).take() {
                return Some(i);
            }
        }
        self.whole_wanted.store(false, SeqCst);
        None
    }

    pub fn live_image(&self) -> Option<Img> {
        lock(&self.live).1.clone()
    }

    pub fn live_picture(&self) -> Option<Vec<u8>> {
        self.live_image().map(|i| i.jpeg(72))
    }

    /// The picture with its number, when it is another one than `known` and not an old one.
    pub fn live_numbered(&self, known: u64) -> Option<(u64, Vec<u8>)> {
        let (n, i) = {
            let l = lock(&self.live);
            if l.0 == known || l.2.is_none_or(|t| t.elapsed() > LIVE_OLD) {
                return None;
            }
            (l.0, l.1.clone()?)
        };
        Some((n, i.jpeg(72)))
    }

    pub fn forget_live(&self) {
        *lock(&self.live) = (0, None, None);
    }

    // ---- the state as the page wants it ----

    pub fn state(&self) -> Value {
        let (phase, bot, problem) = {
            let i = self.inner();
            (i.phase, i.bot.clone(), i.problem.clone())
        };
        let mut s = Map::new();
        let mut name = match phase {
            Phase::Stopped => "stopped",
            Phase::Starting => "starting",
            Phase::Running => "running",
            Phase::Stopping => "stopping",
            Phase::Problem => "problem",
        };
        s.insert("version".into(), env!("CARGO_PKG_VERSION").into());
        s.insert("doing".into(), Value::Null);
        s.insert("until".into(), Value::Null);
        s.insert("account".into(), Value::Null);
        s.insert("turn".into(), Value::Null);
        s.insert("next".into(), json!({}));
        s.insert("builders".into(), json!([]));
        s.insert("clangames".into(), Value::Null);
        s.insert("stats".into(), Value::Null);
        if let Some(b) = &bot {
            let (text, args) = b.doing_now();
            s.insert("doing".into(), json!({ "text": text, "args": args }));
            s.insert("account".into(), b.account().into());
            s.insert("turn".into(), Some(b.next_time("turn")).filter(|t| *t > 0.0).into());
            if phase == Phase::Running {
                let rest = b.resting();
                if self.ctl.is_paused() {
                    name = "paused";
                } else if let Some((until, why)) = rest {
                    name = "resting";
                    s.insert("doing".into(), json!({ "text": why, "args": [] }));
                    s.insert("until".into(), until.into());
                } else if self.ctl.hold() > b.now() && (self.ctl.still.load(SeqCst) || self.ctl.conflict.load(SeqCst)) {
                    name = "resting";
                    let why = if self.ctl.conflict.load(SeqCst) { "This village is open on another device" } else { "On a break, so that you can play" };
                    s.insert("doing".into(), json!({ "text": why, "args": [] }));
                    s.insert("until".into(), self.ctl.hold().into());
                }
            }
            s.insert("next".into(), crate::jobs::next(b));
            s.insert("builders".into(), crate::jobs::builders(b));
            s.insert("clangames".into(), crate::jobs::clan_games(b));
            s.insert("stats".into(), b.stat(|s| stats(s)));
        } else {
            s.insert("stats".into(), stats(&core3::Stats::new(host::sys::now())));
            s.extend(self.inner().last.clone());
        }
        s.insert("phase".into(), name.into());
        s.insert("problem".into(), problem.filter(|_| phase == Phase::Problem)
            .map_or(Value::Null, |p| json!({ "text": p.text, "args": p.args, "help": p.help })));
        s.insert("question".into(), lock(&self.question).0.as_ref().map_or(Value::Null, |(t, a)| json!({ "text": t, "args": a })));
        s.insert("accounts".into(), crate::accounts::list());
        s.insert("scripts".into(), scripts().into());
        s.insert("community".into(), self.sharing().into());
        s.insert("site".into(), self.website().show());
        s.insert("languages".into(), crate::words::list());
        s.insert("prefs".into(), self.prefs.all());
        s.insert("web".into(), lock(&self.web_address).clone().into());
        s.insert("frame".into(), lock(&self.live).0.into());
        let i = self.inner();
        s.insert("battles".into(), i.battles.clone().into());
        s.insert("checks".into(), i.checks.clone());
        s.insert("update".into(), i.update.clone());
        Value::Object(s)
    }

    /// Keep the numbers of the session on the screen after the bot stopped.
    pub fn session_over(&self) {
        let mut i = self.inner();
        if let Some(b) = i.bot.take() {
            let now = b.now();
            b.stat(|s| s.pause(now));
            i.last = Map::from_iter([("stats".to_string(), b.stat(|s| stats(s)))]);
        }
    }

    pub fn values(&self, account: Option<&str>) -> Value {
        let c = config::load(account);
        let all: Map<String, Value> = config::catalogue()["settings"].as_array().into_iter().flatten()
            .filter_map(|s| s["key"].as_str()).map(|k| (k.to_string(), c.get(k))).collect();
        json!({ "account": account, "values": all, "own": account.map(own_keys).unwrap_or_default() })
    }
}

/// The buttons of the window, for Telegram.
struct Phone(std::sync::Weak<App>);

impl smart::remote::Host for Phone {
    fn config(&self) -> config::Config {
        config::load(None)
    }

    fn status(&self) -> smart::remote::Status {
        let Some(a) = self.0.upgrade() else { return Default::default() };
        let now = host::sys::now();
        smart::remote::Status {
            running: a.active(), paused: a.ctl.is_paused(), hold: (a.ctl.hold() - now).max(0.0), stats: a.bot().map(|b| b.stat(|s| s.clone())), now,
        }
    }

    fn command(&self, what: smart::remote::Command) -> bool {
        use smart::remote::Command::*;
        let Some(a) = self.0.upgrade() else { return false };
        let on = a.active();
        match what {
            Start => return !on && crate::run::start(&a).is_ok(),
            _ if !on => return false,
            Stop => crate::run::stop(&a),
            Pause => a.ctl.pause(true),
            Resume => a.ctl.pause(false),
            Recover => {
                a.ctl.pause(false);
                a.ctl.ask_recovery();
            }
        }
        a.changed();
        true
    }

    fn hold(&self, minutes: f64) {
        if let Some(a) = self.0.upgrade() {
            a.ctl.set_hold(if minutes > 0.0 { host::sys::now() + minutes * 60.0 } else { 0.0 });
            a.changed();
        }
    }

    fn screenshot(&self) -> Option<Vec<u8>> {
        Some(self.0.upgrade()?.bot()?.dev.screenshot().ok()?.png())
    }

    fn builder_accounts(&self) -> Vec<String> {
        village::timers::list().into_iter().map(|t| t.account).collect()
    }

    fn builders(&self, account: &str) -> String {
        let none = village::timers::Times { account: account.into(), updated_at: 0.0, free: None, items: vec![] };
        village::timers::text(village::timers::list().iter().find(|t| t.account == account).unwrap_or(&none), host::sys::now())
    }
}

fn own_keys(account: &str) -> Vec<String> {
    config::own_settings(account).into_iter().map(|(k, _, _)| k).collect()
}

fn stats(s: &core3::Stats) -> Value {
    let at = |t: Option<f64>| t.map_or(Value::Null, Value::from);
    json!({
        "started": s.started, "paused_since": at(s.paused_since), "paused_total": s.paused_total, "attacks": s.attacks,
        "gold": s.gold, "elixir": s.elixir, "dark": s.dark, "stars": s.stars,
        "townhalls": s.townhalls.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect::<Map<_, _>>(),
        "walls": s.walls, "troops_donated": s.troops_donated, "spells_donated": s.spells_donated, "requests_answered": s.requests_answered,
        "builder": { "attacks": s.builder.attacks, "status": s.builder.status, "gold": s.builder.gold, "elixir": s.builder.elixir,
            "resources_at": at(s.builder.resources_at), "cart_at": at(s.builder.cart_at) },
    })
}

/// Attack scripts in the folder CSV/Attack.
fn scripts() -> Vec<String> {
    static KEPT: OnceLock<Mutex<(Option<Instant>, Vec<String>)>> = OnceLock::new();
    let mut k = lock(KEPT.get_or_init(Default::default));
    if k.0.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) {
        let mut names: Vec<String> = [paths::data("CSV/Attack"), paths::app("CSV/Attack")].iter().filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|d| d.flatten()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("csv")))
            .filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
        names.sort();
        names.dedup();
        *k = (Some(Instant::now()), names);
    }
    k.1.clone()
}
