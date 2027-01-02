//! The bot's own thread: connect, bring the game to the village, play the accounts one after another, and get going
//! again after whatever went wrong.
use crate::app::{App, Phase};
use crate::farm::{End, Farm, Table};
use core3::device::Adb;
use core3::{actions, config, log, points as p, recovery, say, Battle, Bot, Brain, Frame, Gate, Halt, Pt, Res};
use host::{accounts, devices, emulators, video::Phone};
use serde_json::{json, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

const RELAUNCHES: usize = 3;
/// A game that was just started may show its loading screens for so long.
const LAUNCH_GRACE: f64 = 90.0;
/// (how many, in how many seconds) before the bot gives up
const LOST_LIMIT: (usize, f64) = (3, 1800.0);
const CRASH_LIMIT: (usize, f64) = (5, 1800.0);

pub fn start(app: &Arc<App>) -> Result<(), String> {
    {
        let mut i = app.inner();
        if matches!(i.phase, Phase::Starting | Phase::Running | Phase::Stopping) {
            return Ok(());
        }
        i.phase = Phase::Starting;
        i.problem = None;
        i.battles.clear();
        i.last.clear();
        app.ctl.start(); // before anybody can press Stop
    }
    app.forget_live();
    app.changed();
    app.start_farm();
    let a = app.clone();
    let thread = std::thread::Builder::new().name("bot".into()).stack_size(8 << 20).spawn(move || session(&a)).map_err(|e| e.to_string())?;
    app.inner().thread = Some(thread);
    Ok(())
}

pub fn stop(app: &Arc<App>) {
    let running = {
        let mut i = app.inner();
        let on = matches!(i.phase, Phase::Starting | Phase::Running);
        if on {
            i.phase = Phase::Stopping;
        } else if i.phase == Phase::Problem {
            i.phase = Phase::Stopped;
        }
        on
    };
    if running {
        app.ctl.stop();
    }
    app.stop_farm();
    app.changed();
}

/// Stop and wait, for the end of the program. The bot leaves at its next look at the screen.
pub fn stop_and_wait(app: &Arc<App>, seconds: f64) {
    stop(app);
    let Some(t) = app.inner().thread.take() else { return };
    host::sys::until(seconds, || t.is_finished());
}

/// What the user can do about it, for the reasons that are known.
fn help_for(why: &Halt) -> (&'static str, &'static str) {
    match why {
        Halt::DeviceLost(_) => ("The emulator does not answer", "Open it, wait until Android has started and press Start again."),
        _ => ("The bot had to stop", "Look at the last lines of the log. Pressing Start again is safe."),
    }
}

fn session(app: &Arc<App>) {
    log::start_session();
    let awake = host::sys::Awake::new();
    let over = run_until_stopped(app);
    drop(awake);
    app.ctl.stop();
    app.session_over();
    match over {
        Ok(()) | Err(Halt::Stopped) => {
            say!("[BOT] Stopped");
            app.set_phase(Phase::Stopped);
        }
        Err(e) => {
            say!("[BOT] Stopped: {e}");
            let (text, help) = help_for(&e);
            match &e {
                Halt::Failed(s) if !s.is_empty() => app.problem(s, &[], help),
                _ => app.problem(text, &[], help),
            }
            app.remote().message(&format!("The bot stopped: {e}"));
        }
    }
    log::end_session();
}

/// Counts what happened lately. True when it was too often.
fn too_often(times: &mut Vec<f64>, now: f64, limit: (usize, f64)) -> bool {
    times.retain(|t| now - t < limit.1);
    times.push(now);
    times.len() > limit.0
}

fn run_until_stopped(app: &Arc<App>) -> Res<()> {
    let (mut lost, mut crashes) = (vec![], vec![]);
    let vision = app.vision();
    let mut bot: Option<(Arc<Adb>, Arc<Bot>)> = None;
    let mut table = Table::default();
    loop {
        let done = catch_unwind(AssertUnwindSafe(|| {
            let c = config::load(None);
            let choice = emulators::Choice::of(&c);
            emulators::ensure_ready(&app.ctl, &choice)?;
            if !devices::start_adb() {
                return Err(Halt::Failed("The program adb is missing or does not start. Install Clash Rekt Bot again.".into()));
            }
            // the numbers of the session go on when the emulator was started again
            let (adb, b) = bot.get_or_insert_with(|| {
                let adb = Arc::new(Adb::new(app.ctl.clone(), &choice.host, &choice.port.to_string()));
                *adb.gone.write().unwrap() = Some(Box::new(|| emulators::is_gone(&emulators::Choice::of(&config::load(None)))));
                let b = Arc::new(Bot::new(Arc::new(Phone(adb.clone())), app.ctl.clone(), vision.clone(), c));
                connect(app, &b);
                (adb, b)
            });
            adb.set_port(&choice.port.to_string());
            devices::wait_ready(&app.ctl, adb, choice.kind, 120.0)?;
            app.inner().bot = Some(b.clone());
            app.set_phase(Phase::Running);
            play(app, b, &mut table)
        }));
        let now = host::sys::now();
        let why = match done {
            Ok(Ok(end)) => {
                say!("[BOT] Finished: {end}");
                app.remote().message(&format!("The bot is finished: {end}"));
                return Ok(());
            }
            Ok(Err(e)) => e,
            Err(panic) => Halt::Lost(format!("an error in the program: {}", crate::text_of(&panic))),
        };
        match why {
            Halt::Stopped => return Err(Halt::Stopped),
            Halt::Failed(_) => return Err(why),
            Halt::DeviceLost(ref text) => {
                if too_often(&mut lost, now, LOST_LIMIT) {
                    say!("[WATCHDOG] The emulator was lost 4 times in 30 minutes, stopping");
                    return Err(why);
                }
                say!("[WATCHDOG] {text}");
                app.set_phase(Phase::Starting);
                let choice = emulators::Choice::of(&config::load(None));
                let again = emulators::restart(&app.ctl, &choice)?;
                say!("[WATCHDOG] {}", if again { "The emulator was started again, going on" } else { "Waiting for the emulator to come back" });
                pause(app, 5.0)?;
            }
            other => {
                if too_often(&mut crashes, now, CRASH_LIMIT) {
                    say!("[WATCHDOG] 6 errors in 30 minutes, stopping the bot");
                    return Err(Halt::Failed("The same thing went wrong again and again".into()));
                }
                say!("[WATCHDOG] {other}. Beginning again in 15 s");
                pause(app, 15.0)?;
            }
        }
    }
}

/// Wait without a bot; Stop ends it.
fn pause(app: &App, seconds: f64) -> Res<()> {
    let end = host::sys::now() + seconds;
    while host::sys::now() < end {
        app.ctl.check()?;
        host::sys::nap(0.1);
    }
    Ok(())
}

/// The smart features, and the window as a listener on top of them.
struct Watching {
    app: std::sync::Weak<App>,
    smart: smart::Smart,
}

impl Brain for Watching {
    fn skip_base(&self, b: &Bot, f: &Frame, offered: [i64; 3], strategy: &str) -> bool {
        self.smart.skip_base(b, f, offered, strategy)
    }
    fn entry_point(&self, b: &Bot, f: &Frame, townhall: Pt) -> Pt {
        self.smart.entry_point(b, f, townhall)
    }
    fn battle_ended(&self, b: &Bot, f: &Frame, battle: &Battle) {
        if let Some(a) = self.app.upgrade() {
            a.battle(battle, b.account(), b.now());
        }
        self.smart.battle_ended(b, f, battle);
    }
    fn at_home(&self, b: &Bot, f: &Frame) -> Res<Option<Gate>> {
        self.smart.at_home(b, f)
    }
    fn storages_full(&self, b: &Bot, f: &Frame) -> Res<Option<Gate>> {
        self.smart.storages_full(b, f)
    }
    fn heal(&self, b: &Bot, f: &Frame, key: &str) -> bool {
        self.smart.heal(b, f, key)
    }
    fn rescue(&self, b: &Bot) -> Res<bool> {
        self.smart.rescue(b)
    }
    fn event(&self, b: &Bot, kind: &str, text: &str, data: Value, f: Option<&Frame>) {
        self.smart.event(b, kind, text, data, f);
    }
}

fn connect(app: &Arc<App>, b: &Arc<Bot>) {
    let links = smart::Links {
        walls_left: Box::new(|b| village::walls::any_left(b, village::walls::Village::Home)),
        craft_due: Box::new(clan::forge::craft_due),
        builder_visit: Box::new(village::builder::next_visit),
        ..Default::default()
    };
    let smart = smart::Smart::new(Box::new(crate::entry::point)).links(links).remote(app.remote()).community(app.community());
    b.set_brain(Arc::new(Watching { app: Arc::downgrade(app), smart }));
    smart::events::start_session(b);
    let weak = Arc::downgrade(app);
    *b.changed.lock().unwrap() = Some(Box::new(move |_| {
        if let Some(a) = weak.upgrade() {
            a.changed();
        }
    }));
    let weak = Arc::downgrade(app);
    *b.watcher.write().unwrap() = Some(Box::new(move |f| {
        if let Some(a) = weak.upgrade() {
            a.saw(f);
        }
    }));
}

/// Everything from the start of the game to a wanted end.
fn play(app: &App, b: &Bot, table: &mut Table) -> Res<String> {
    b.doing("Opening Clash of Clans", &[]);
    b.fix_screen_size()?;
    guarded(b, reach_village)?;
    say!("[STARTUP] App ready");
    // left halfway, the accounts would never be changed
    for _ in 0..3 {
        if guarded(b, |b| first_account(app, b, table))?.is_some() {
            break;
        }
    }
    say!("[BOT] Main loop started");
    // a village that was under attack while it was closed can't do anything until that is over
    let mut check_attack = true;
    loop {
        let round = guarded(b, |b| {
            b.pause_point()?;
            wait_for_maintenance(b)?;
            if std::mem::take(&mut check_attack) {
                chores::login::wait_for_attack_to_end(b)?;
            }
            settle(b)?;
            chores::intro::run(b)?;
            Farm::new(b, table).play()
        })?;
        match round {
            None => {} // a recovery: begin again
            Some(End::Finished(why)) => return Ok(why),
            Some(End::Relaunch) => {
                b.start_game();
                b.later("fresh start", LAUNCH_GRACE);
                guarded(b, reach_village)?;
                check_attack = true;
            }
            Some(End::NextAccount) => {
                if guarded(b, |b| next_account(b, table))?.is_none() {
                    guarded(b, |b| open_account(b, table))?;
                }
                check_attack = true;
            }
        }
    }
}

/// Do a part that may lose its way or be left by "Run recovery": then recover and give None.
fn guarded<T>(b: &Bot, part: impl FnOnce(&Bot) -> Res<T>) -> Res<Option<T>> {
    b.ctl.may_recover.store(true, SeqCst);
    let r = part(b);
    b.ctl.may_recover.store(false, SeqCst);
    let asked = match r {
        Ok(v) => return Ok(Some(v)),
        Err(Halt::Restarted) => return Ok(None),
        Err(Halt::Lost(why)) => {
            say!("[RECOVERY] {why}");
            false
        }
        Err(Halt::Recovery) => {
            say!("[RECOVERY] You asked for a recovery");
            b.ctl.recovery_done();
            true
        }
        Err(e) => return Err(e),
    };
    b.doing("Finding the way back to the village", &[]);
    match recovery::run(b, asked) {
        Ok(()) | Err(Halt::Restarted) => {}
        Err(e) => return Err(e),
    }
    b.later("fresh start", LAUNCH_GRACE);
    b.wait(2.0)?;
    Ok(None)
}

/// Start the game when it is closed and wait until the village shows.
fn reach_village(b: &Bot) -> Res<()> {
    say!("[STARTUP] Checking game state");
    let (mut launched, mut again, mut in_front, mut reopened) = (0.0, 0, 0.0, 0);
    if !b.game_running() || !b.game_in_front() {
        b.wait_for_android(60.0)?;
        b.start_game();
        launched = b.now();
        b.wait(5.0)?;
    }
    loop {
        b.pause_point()?;
        let f = b.grab()?;
        if b.vision.find(&f, "app_loading", 0.85, None).is_some() {
            if launched == 0.0 {
                launched = b.now();
            }
            // a loading screen that never ends needs a new start, too
            if b.now() - launched < LAUNCH_GRACE * 2.0 {
                b.wait(3.0)?;
                continue;
            }
        }
        if b.vision.is_home(&f) || b.vision.is_builder_base(&f) {
            return Ok(());
        }
        match chores::login::check(b, &f)? {
            Some("maintenance_break") => {
                wait_for_maintenance(b)?;
                launched = b.now();
                continue;
            }
            Some(_) => continue,
            None => {}
        }
        let waited = b.now() - launched;
        // the emulator opens its own start page a few seconds after Android and can be in front of the game or swallow its start
        if waited < LAUNCH_GRACE && reopened < 5 && b.now() - in_front > 8.0 {
            in_front = b.now();
            if !b.game_running() || !b.game_in_front() {
                say!("[STARTUP] The game is not in front, opening it again");
                reopened += 1;
                b.start_game();
                b.wait(4.0)?;
                continue;
            }
        }
        if waited < LAUNCH_GRACE {
            if waited > 25.0 && actions::close_popups(b, 1)?.is_none() {
                actions::reward_scene(b, waited > 30.0)?;
            }
            b.wait(3.0)?;
            continue;
        }
        if let Some(n) = b.game_display().filter(|n| *n > 0) {
            say!("[STARTUP] Clash of Clans is on Android display {n}, the bot can only see the main display");
            return Err(Halt::Failed("The emulator keeps the game on a second screen that the bot cannot see. In MuMu Player open Settings, \
                Other, and switch off \"Keep running in the background\". Then restart MuMu and press Start again.".into()));
        }
        again += 1;
        if again > RELAUNCHES {
            b.save_picture(&f, "startup_stuck");
            return Err(Halt::Failed("The game does not reach the village. It may ask for an update: look at the emulator, update the \
                game there, then press Start again.".into()));
        }
        say!("[STARTUP] Not on home village, relaunching app");
        recovery::restart_game(b)?;
        launched = b.now();
    }
}

/// A break for maintenance: look every two seconds, start the game again every five minutes.
fn wait_for_maintenance(b: &Bot) -> Res<()> {
    let there = |b: &Bot| Ok::<_, Halt>(b.find("maintenance_break", 0.85, None)?.is_some());
    if !there(b)? {
        return Ok(());
    }
    say!("[MAIN] Maintenance break detected");
    b.doing("The game has a maintenance break", &[]);
    let mut restart = b.now() + 60.0;
    while there(b)? {
        b.pause_point()?;
        b.wait(10.0)?;
        if b.now() >= restart {
            say!("[MAIN] Restarting Clash of Clans to see whether the break is over");
            recovery::restart_game(b)?;
            restart = b.now() + 300.0;
        }
    }
    say!("[MAIN] Maintenance break cleared");
    Ok(())
}

/// Close what the game shows when a village is opened.
fn settle(b: &Bot) -> Res<()> {
    b.doing("Waiting for the village", &[]);
    let end = b.now() + 30.0;
    while b.now() < end {
        b.pause_point()?;
        let f = b.grab()?;
        if b.vision.is_home(&f) || b.vision.is_builder_base(&f) {
            return Ok(());
        }
        match chores::login::check(b, &f)? {
            Some("maintenance_break") => wait_for_maintenance(b)?,
            Some(_) => {}
            None => b.wait(1.0)?,
        }
    }
    Ok(())
}

// ---- several accounts ----

fn use_account(b: &Bot, name: &str) {
    b.set_account(Some(name));
    let own = config::own_settings(name);
    if !own.is_empty() {
        let list: Vec<String> = own.iter().map(|(k, _, v)| if api_secret(k) { k.clone() } else { format!("{k}={v}") }).collect();
        say!("[CONFIG] Settings only for this account: {}", list.join(", "));
    }
}

fn api_secret(key: &str) -> bool {
    ["TOKEN", "PASSWORD", "WEBHOOK", "CHAT_ID"].iter().any(|w| key.contains(w))
}

fn first_account(app: &App, b: &Bot, table: &mut Table) -> Res<()> {
    let c = b.cfg();
    if !c.on("MULTI_VILLAGE_ENABLED") {
        table.names.clear();
        b.set_account(None);
        return Ok(());
    }
    let count = c.int("VILLAGE_COUNT").max(0) as usize;
    if accounts::calibrated() < count.max(1) {
        b.doing("Learning your accounts", &[]);
        accounts::calibrate(b, count, &mut |text, args| app.ask(text, args))?;
        for at in [p::HOME_CLOSE_PROFILES, p::HOME_CLOSE_SETTINGS] {
            b.tap(at)?;
            b.wait(1.0)?;
        }
        b.tap_away()?;
        if !recovery::wait_for_home(b, 30.0)? {
            return core3::lost("The village did not show after the accounts were read");
        }
    }
    let current = table.name().map(String::from);
    table.names = accounts::enabled();
    let wanted = current.or_else(|| Some(c.text("START_PROFILE"))).unwrap_or_default();
    table.current = table.names.iter().position(|n| *n == wanted).unwrap_or(0);
    if table.names.is_empty() {
        say!("[PROFILES] No account is switched on, playing the village that is open");
        return Ok(());
    }
    open_account(b, table)
}

/// Log in to the account of the table. After three tries the village that is open is played.
fn open_account(b: &Bot, table: &mut Table) -> Res<()> {
    let Some(name) = table.name().map(String::from) else { return Ok(()) };
    say!("[PROFILE] Switching to {name}");
    b.doing("Opening the next account", &[]);
    table.since = b.now();
    for _ in 0..3 {
        // from the tap on it on, its settings count: whatever comes in between, that village is the one that opens
        if accounts::switch(b, &name, &mut || use_account(b, &name))? {
            table.since = b.now();
            b.later("turn", b.cfg().num("VILLAGE_SWITCH_MINUTES").max(1.0) * 60.0); // for the plan in the window
            return Ok(());
        }
        recovery::run(b, false)?;
        recovery::wait_for_home(b, 60.0)?;
    }
    say!("[PROFILE] {name} could not be opened (3 tries), going on with the village that is open. If this keeps happening, use \
          \"Forget all\" on the Accounts page, so that the bot learns the accounts again");
    Ok(())
}

fn next_account(b: &Bot, table: &mut Table) -> Res<()> {
    let now = table.name().map(String::from);
    let names = accounts::enabled(); // may have changed in the window
    if names.is_empty() {
        return Ok(());
    }
    let at = now.and_then(|n| names.iter().position(|x| *x == n));
    table.current = at.map_or(0, |i| (i + 1) % names.len());
    table.names = names;
    open_account(b, table)
}

// ---- the check in the settings ----

/// Look at everything the bot needs, one after another: [{name, ok, text, args, fix}]
pub fn check(app: &Arc<App>) -> Value {
    let mut list: Vec<Value> = vec![];
    let line = |name: &str, ok: bool, text: &str, args: &[&str], fix: &str| json!({ "name": name, "ok": ok, "text": text, "args": args, "fix": fix });
    let c = config::load(None);
    let choice = emulators::Choice::of(&c);
    if !devices::start_adb() {
        return json!([line("Connection program", false, "adb is missing or does not start. Install Clash Rekt Bot again.", &[], "")]);
    }
    let ctl = Arc::new(core3::Control::default());
    ctl.start();
    let adb = Arc::new(Adb::new(ctl.clone(), &choice.host, &choice.port.to_string()));
    let address = adb.address();
    // not open: one try is enough, in case it is open under a name the bot does not know
    let gone = emulators::is_gone(&choice);
    if devices::wait_ready(&ctl, &adb, choice.kind, if gone { 0.5 } else { 6.0 }).is_err() {
        let text = if gone { "{0} is not open." } else { "{0} does not answer at {1}. Is ADB switched on in its settings?" };
        return json!([line("Emulator", false, text, &[choice.kind.name(), &address], if gone { "emulator" } else { "" })]);
    }
    list.push(line("Emulator", true, "{0} answers.", &[choice.kind.name()], ""));
    let b = Bot::new(Arc::new(Phone(adb)), ctl, app.vision(), c);
    let installed = b.dev.shell(&format!("pm path {}", core3::PACKAGE)).contains("package:");
    let open = installed && b.game_running() && b.game_in_front();
    list.push(match (installed, open) {
        (false, _) => line("Clash of Clans", false, "It is not installed in this emulator.", &[], ""),
        (_, false) => line("Clash of Clans", false, "It is not open.", &[], "game"),
        _ => line("Clash of Clans", true, "Installed and open.", &[], ""),
    });
    let Ok(f) = b.grab_plain() else {
        list.push(line("Screen", false, "The emulator gives no picture.", &[], ""));
        return list.into();
    };
    let good = (f.img.w, f.img.h) == (1600, 900);
    list.push(line("Screen size", good, if good { "1600 × 900, as needed." } else { "It is {0} × {1}. The bot needs 1600 × 900." },
        &[&f.img.w.to_string(), &f.img.h.to_string()], if good { "" } else { "screen" }));
    if good && open {
        let known = devices::check_home(&app.vision(), &f).is_none();
        list.push(line("Village", known, if known { "The bot knows this village." } else {
            "The bot does not see the village. Open the home village, close every window in the game and check that the game is in English." }, &[], ""));
    }
    if !core3::ocr::program().is_some() {
        // the Windows installer brings it; elsewhere it is one command
        let command = if cfg!(target_os = "macos") { "brew install tesseract" } else if std::path::Path::new("/usr/bin/pacman").exists() { "sudo pacman -S tesseract tesseract-data-eng" } else { "sudo apt install tesseract-ocr" };
        let text = if cfg!(windows) { "Tesseract is missing. Some jobs can't read numbers and names without it." } else {
            "Tesseract is missing. Some jobs can't read numbers and names without it. Open Terminal and enter: {0}" };
        list.push(line("Text reader", false, text, &[command], "reader"));
    }
    list.into()
}

fn short_bot(app: &Arc<App>, seconds: f64) -> Result<Bot, String> {
    if app.active() {
        return Err("Stop the bot first.".into());
    }
    let c = config::load(None);
    let choice = emulators::Choice::of(&c);
    let ctl = Arc::new(core3::Control::default());
    ctl.start();
    let adb = Arc::new(Adb::new(ctl.clone(), &choice.host, &choice.port.to_string()));
    devices::wait_ready(&ctl, &adb, choice.kind, seconds).map_err(|e| e.to_string())?;
    Ok(Bot::new(Arc::new(Phone(adb)), ctl, app.vision(), c))
}

pub fn fix_screen(app: &Arc<App>) -> Result<(), String> {
    short_bot(app, 6.0)?.fix_screen_size().map(|_| ()).map_err(|e| e.to_string())
}

/// Start the emulator and wait until Android answers: a check right after the start would call it broken.
pub fn open_emulator(app: &Arc<App>) -> Result<(), String> {
    if app.active() {
        return Err("Stop the bot first.".into());
    }
    emulators::start(None, &emulators::Choice::of(&config::load(None))).map_err(|e| e.to_string())?;
    short_bot(app, 120.0).map(|_| ())
}

/// Open the game and wait until the village shows. Without a village it is left to the check to say what is there.
pub fn open_game(app: &Arc<App>) -> Result<(), String> {
    let b = short_bot(app, 6.0)?;
    b.start_game();
    b.wait(4.0).map_err(|e| e.to_string())?;
    b.wait_until(40.0, 1.5, |b, f| Ok(b.vision.is_home(f).then_some(()))).map(|_| ()).map_err(|e| e.to_string())
}
