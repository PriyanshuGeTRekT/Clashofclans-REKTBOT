//! The bot on the phone: commands and messages with a Telegram bot, messages to a Discord channel.
//!
//! Setup: create a bot with @BotFather, paste its token, send the bot any message, and it replies with the chat id to
//! paste into the app. Only that chat is obeyed. A Discord webhook can only receive, so the commands stay in Telegram.
use crate::web;
use core3::{say, Config, Stats};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const HELP: &str = "/status - what the bot is doing\n/screenshot - the emulator screen\n/start /pause /resume /stop /recover\n\
    /backoff 20 - leave the village alone for 20 minutes\n/summary - results so far\n/builders - when each builder becomes free";
/// Telegram holds a question for new messages this long, so the thread sleeps almost always.
const POLL_SECONDS: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Start,
    Stop,
    Pause,
    Resume,
    Recover,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub running: bool,
    pub paused: bool,
    /// seconds the village is still left alone
    pub hold: f64,
    pub stats: Option<Stats>,
    pub now: f64,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let state = match self {
            Status { running: false, .. } => "stopped".to_string(),
            Status { hold, .. } if *hold > 0.0 => format!("backing off for {} more minute(s)", (*hold / 60.0) as i64 + 1),
            Status { paused: true, .. } => "paused".into(),
            _ => "running".into(),
        };
        write!(f, "Bot is {state}.")?;
        if let Some(s) = &self.stats {
            let [gold, elixir, dark] = [s.gold, s.elixir, s.dark].map(crate::commas);
            write!(f, "\nThis session: {} attack(s) in {}, {gold} gold, {elixir} elixir, {dark} dark.", s.attacks, s.clock(self.now))?;
        }
        Ok(())
    }
}

/// What the remote can do: exactly what the buttons of the app do. Called from the remote's own thread.
pub trait Host: Send + Sync {
    fn config(&self) -> Config;
    fn status(&self) -> Status;
    /// False when it did not work.
    fn command(&self, what: Command) -> bool;
    /// Leave the village alone for so many minutes; 0 ends it.
    fn hold(&self, minutes: f64);
    /// The emulator screen as PNG.
    fn screenshot(&self) -> Option<Vec<u8>>;
    /// Accounts with known builder times; an account without a name is "".
    fn builder_accounts(&self) -> Vec<String>;
    fn builders(&self, account: &str) -> String;
}

/// Where the messages go; tests use a server of their own.
#[derive(Clone)]
pub struct Servers {
    pub telegram: String,
    pub discord: Vec<String>,
}

impl Default for Servers {
    fn default() -> Servers {
        Servers {
            telegram: "https://api.telegram.org".into(),
            discord: vec!["https://discord.com/api/webhooks/".into(), "https://discordapp.com/api/webhooks/".into()],
        }
    }
}

/// One Telegram bot and the chat it obeys.
struct Telegram {
    server: String,
    token: String,
    chat: String,
    quick: ureq::Agent,
    long: ureq::Agent,
}

/// Why a call failed, and how long Telegram wants to be left alone.
struct Refused {
    why: String,
    wait: Option<u64>,
    /// the token is wrong: asking again soon is no use
    token: bool,
}

impl Telegram {
    fn new(server: &str, token: &str, chat: &str) -> Telegram {
        Telegram { server: server.into(), token: token.into(), chat: chat.into(), quick: web::agent(30), long: web::agent(POLL_SECONDS + 15) }
    }

    fn address(&self, method: &str) -> String {
        format!("{}/bot{}/{method}", self.server, self.token)
    }

    fn read(&self, answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, Refused> {
        let (status, v) = web::json(answer, 8 << 20).map_err(|why| Refused { why, wait: None, token: false })?;
        if v["ok"] == true {
            return Ok(v["result"].clone());
        }
        let why = v["description"].as_str().map_or(format!("HTTP {status}"), |d| d.replace(&self.token, "***"));
        Err(Refused { why, wait: v["parameters"]["retry_after"].as_u64(), token: matches!(status, 401 | 404) })
    }

    fn call(&self, agent: &ureq::Agent, method: &str, params: &[(&str, &str)]) -> Result<Value, Refused> {
        self.read(agent.post(self.address(method)).send_form(params.iter().copied()))
    }

    fn send_to(&self, chat: &str, text: &str, keyboard: Option<Value>) {
        let text: String = text.chars().take(4000).collect();
        let keyboard = keyboard.map(|k| k.to_string());
        let mut params = vec![("chat_id", chat), ("text", &text)];
        params.extend(keyboard.as_deref().map(|k| ("reply_markup", k)));
        let mut answer = self.call(&self.quick, "sendMessage", &params);
        if let Err(Refused { wait: Some(s), .. }) = answer {
            std::thread::sleep(Duration::from_secs(s.min(60)));
            answer = self.call(&self.quick, "sendMessage", &params);
        }
        if let Err(e) = answer {
            say!("[REMOTE] could not send a message: {}", e.why);
        }
    }

    fn send(&self, text: &str) {
        self.send_to(&self.chat, text, None);
    }

    fn send_photo(&self, png: &[u8], caption: &str) {
        let line = format!("crb{:016x}{:016x}", fastrand::u64(..), fastrand::u64(..));
        let mut body = vec![];
        for (name, value) in [("chat_id", self.chat.as_str()), ("caption", caption)] {
            body.extend(format!("--{line}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").bytes());
        }
        body.extend(format!("--{line}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"screen.png\"\r\nContent-Type: image/png\r\n\r\n").bytes());
        body.extend(png);
        body.extend(format!("\r\n--{line}--\r\n").bytes());
        let answer = self.quick.post(self.address("sendPhoto")).content_type(format!("multipart/form-data; boundary={line}")).send(&body[..]);
        if let Err(e) = self.read(answer) {
            say!("[REMOTE] could not send the screenshot: {}", e.why);
        }
    }
}

/// A short stand-in for an account name in a button: Telegram takes 64 bytes there, a name can be longer.
fn code(name: &str) -> String {
    format!("{:08x}", name.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)))
}

/// Wait, but not longer than the remote is wanted. True when it has to end.
fn over(stop: &Receiver<()>, wait: Duration) -> bool {
    stop.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected)
}

/// The thread that listens to one Telegram bot.
struct Listener {
    t: Arc<Telegram>,
    host: Arc<dyn Host>,
    stop: Receiver<()>,
    summary_day: String,
}

fn today() -> (String, i64) {
    use chrono::Timelike;
    let now = chrono::Local::now();
    (now.format("%Y-%m-%d").to_string(), now.hour() as i64)
}

impl Listener {
    fn run(mut self) {
        say!("[REMOTE] Telegram remote started");
        let (mut offset, mut pause) = (None, 0);
        while !over(&self.stop, Duration::ZERO) {
            let asked = Instant::now();
            match self.updates(offset) {
                Ok(list) => {
                    if pause > 0 {
                        say!("[REMOTE] Telegram is answering again");
                    }
                    pause = 0;
                    if over(&self.stop, Duration::ZERO) {
                        break; // new settings: the next listener gets these messages
                    }
                    for u in &list {
                        offset = u["update_id"].as_i64().map(|i| i + 1).or(offset);
                        self.obey(u);
                    }
                    self.daily_summary();
                    // an empty answer at once would make this loop spin
                    if list.is_empty() && asked.elapsed() < Duration::from_secs(1) && over(&self.stop, Duration::from_secs(1)) {
                        break;
                    }
                }
                Err(e) => {
                    let most = if e.token { 600 } else { 120 };
                    if pause == 0 {
                        say!("[REMOTE] Telegram is not answering ({}), trying again in 30 s, then less often", e.why);
                    }
                    pause = e.wait.unwrap_or((pause * 2).clamp(30, most)).min(3600);
                    if over(&self.stop, Duration::from_secs(pause)) {
                        break;
                    }
                }
            }
        }
        say!("[REMOTE] Telegram remote stopped");
    }

    fn updates(&self, offset: Option<i64>) -> Result<Vec<Value>, Refused> {
        let (seconds, from) = (POLL_SECONDS.to_string(), offset.map(|o| o.to_string()));
        let mut params = vec![("timeout", seconds.as_str()), ("allowed_updates", r#"["message","callback_query"]"#)];
        params.extend(from.as_deref().map(|o| ("offset", o)));
        Ok(self.t.call(&self.t.long, "getUpdates", &params)?.as_array().cloned().unwrap_or_default())
    }

    fn obey(&self, update: &Value) {
        let tapped = &update["callback_query"];
        if tapped.is_object() {
            if tapped["message"]["chat"]["id"].to_string() == self.t.chat {
                self.button(tapped);
            }
            return;
        }
        let (chat, Some(text)) = (&update["message"]["chat"]["id"], update["message"]["text"].as_str()) else { return };
        let chat = chat.to_string();
        if self.t.chat.is_empty() {
            self.t.send_to(&chat, &format!("Your chat id is {chat}. Paste it into Clash Rekt Bot (Smart > Phone remote), then send /status."), None);
        } else if chat == self.t.chat {
            self.command(text); // anybody else is not answered at all
        }
    }

    fn button(&self, tapped: &Value) {
        let _ = self.t.call(&self.t.quick, "answerCallbackQuery", &[("callback_query_id", tapped["id"].as_str().unwrap_or(""))]);
        if let Some(wanted) = tapped["data"].as_str().and_then(|d| d.strip_prefix("builders:")) {
            match self.host.builder_accounts().iter().find(|n| code(n) == wanted) {
                Some(name) => self.t.send(&self.host.builders(name)),
                None => self.t.send("That account is no longer there. Send /builders again."),
            }
        }
    }

    fn command(&self, text: &str) {
        let mut words = text.split_whitespace();
        let name = words.next().unwrap_or("").to_lowercase();
        let what = match name.split('@').next().unwrap_or("") {
            "/start" => Command::Start,
            "/stop" => Command::Stop,
            "/pause" => Command::Pause,
            "/resume" => Command::Resume,
            "/recover" => Command::Recover,
            "/status" => return self.t.send(&self.host.status().to_string()),
            "/summary" => return self.t.send(&format!("{}\n\n{}", self.host.status(), crate::summary())),
            "/builders" => return self.builders(),
            "/screenshot" => return self.screenshot(),
            "/backoff" => {
                let minutes = words.next().and_then(|m| m.replace(',', ".").parse::<f64>().ok()).filter(|m| m.is_finite()).unwrap_or(20.0).clamp(0.0, 1440.0);
                self.host.hold(minutes);
                return self.t.send(&if minutes > 0.0 { format!("Leaving the village alone for {minutes} minute(s).") } else { "Back-off cancelled.".into() });
            }
            _ => return self.t.send(HELP),
        };
        if !self.host.command(what) {
            return self.t.send("That did not work.");
        }
        over(&self.stop, Duration::from_millis(1500)); // the answer shows what came of it
        self.t.send(&self.host.status().to_string());
    }

    fn screenshot(&self) {
        match self.host.screenshot() {
            Some(png) => self.t.send_photo(&png, self.host.status().to_string().lines().next().unwrap_or("")),
            None => self.t.send("No screenshot: is the emulator running?"),
        }
    }

    fn builders(&self) {
        let names = self.host.builder_accounts();
        match &names[..] {
            [] => self.t.send(&self.host.builders("")),
            [one] => self.t.send(&self.host.builders(one)),
            _ => {
                let rows: Vec<Value> = names.iter().map(|n| {
                    json!([{"text": if n.is_empty() { "This village" } else { n }, "callback_data": format!("builders:{}", code(n))}])
                }).collect();
                self.t.send_to(&self.t.chat, "Builders: which account?", Some(json!({"inline_keyboard": rows})));
            }
        }
    }

    fn daily_summary(&mut self) {
        let (day, hour) = today();
        if self.t.chat.is_empty() || day == self.summary_day {
            return;
        }
        let c = self.host.config();
        if c.on("SMART_TELEGRAM_DAILY_SUMMARY") && hour >= c.int("SMART_TELEGRAM_SUMMARY_HOUR") {
            self.summary_day = day;
            self.t.send(&format!("Daily summary\n{}\n\n{}", self.host.status(), crate::learn::summary()));
        }
    }
}

enum Note {
    Telegram(Arc<Telegram>, String),
    /// address, text, and whether this is the test of a new address
    Discord(String, String, bool),
}

fn post_discord(agent: &ureq::Agent, address: &str, text: &str) -> bool {
    let text: String = text.chars().take(1900).collect();
    let body = json!({ "content": text }).to_string();
    let post = || web::json(agent.post(address).content_type("application/json").send(&body), 1 << 16);
    let mut answer = post();
    if let Ok((429, v)) = &answer {
        std::thread::sleep(Duration::from_secs_f64(v["retry_after"].as_f64().unwrap_or(5.0).clamp(1.0, 60.0)));
        answer = post();
    }
    match answer {
        Ok((status, _)) if status < 300 => return true,
        Ok((status, _)) => say!("[REMOTE] Discord refused the message (HTTP {status})"),
        Err(why) => say!("[REMOTE] could not reach Discord: {why}"),
    }
    false
}

/// Sends the messages one after the other, so the bot never waits for the internet.
fn send_notes(notes: Receiver<Note>) {
    let agent = web::agent(15);
    for note in notes {
        match note {
            Note::Telegram(t, text) => t.send(&text),
            Note::Discord(address, text, test) => {
                if post_discord(&agent, &address, &text) && test {
                    say!("[REMOTE] Discord test message sent: check the channel");
                }
            }
        }
    }
}

struct Line {
    telegram: Arc<Telegram>,
    /// dropped to end the listener
    _alive: Sender<()>,
}

pub struct Remote {
    host: Arc<dyn Host>,
    servers: Servers,
    line: Mutex<Option<Line>>,
    notes: SyncSender<Note>,
    tested: Mutex<String>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Remote {
    pub fn new(host: Arc<dyn Host>) -> Arc<Remote> {
        Remote::with_servers(host, Servers::default())
    }

    pub fn with_servers(host: Arc<dyn Host>, servers: Servers) -> Arc<Remote> {
        let (notes, inbox) = sync_channel(100);
        let _ = std::thread::Builder::new().name("messages".into()).spawn(move || send_notes(inbox));
        Arc::new(Remote { host, servers, line: Mutex::new(None), notes, tested: Default::default() })
    }

    /// Start, change or end the Telegram listener to match the settings. Call it at the start of the app and whenever a
    /// SMART_TELEGRAM_ setting changed.
    pub fn apply(&self, c: &Config) {
        let (token, chat) = (c.text("SMART_TELEGRAM_TOKEN").trim().to_string(), c.text("SMART_TELEGRAM_CHAT_ID").trim().to_string());
        let mut line = lock(&self.line);
        if !c.on("SMART_TELEGRAM_ENABLED") || token.is_empty() {
            *line = None;
            return;
        }
        if line.as_ref().is_some_and(|l| l.telegram.token == token && l.telegram.chat == chat) {
            return;
        }
        *line = None;
        if !token.chars().all(|c| c.is_ascii_alphanumeric() || ":_-".contains(c)) {
            say!("[REMOTE] The Telegram token is not complete: copy it from @BotFather again");
            return;
        }
        let telegram = Arc::new(Telegram::new(&self.servers.telegram, &token, &chat));
        let (alive, stop) = channel();
        let listener = Listener { t: telegram.clone(), host: self.host.clone(), stop, summary_day: today().0 };
        match std::thread::Builder::new().name("telegram".into()).spawn(move || listener.run()) {
            Ok(_) => *line = Some(Line { telegram, _alive: alive }),
            Err(e) => say!("[REMOTE] The Telegram remote could not start: {e}"),
        }
    }

    /// Does the remote run, and does it know its chat?
    pub fn connected(&self) -> bool {
        lock(&self.line).as_ref().is_some_and(|l| !l.telegram.chat.is_empty())
    }

    fn webhook(&self, c: &Config) -> Option<String> {
        let address = c.text("SMART_DISCORD_WEBHOOK").trim().to_string();
        let good = self.servers.discord.iter().any(|p| address.starts_with(p));
        if !good && !address.is_empty() {
            say!("[REMOTE] The Discord address is not a webhook address (https://discord.com/api/webhooks/...)");
        }
        good.then_some(address)
    }

    /// News about a battle, to where the settings want it. Returns at once.
    pub fn tell(&self, c: &Config, text: &str) {
        if c.on("SMART_TELEGRAM_NOTIFY_ATTACKS") {
            self.message(text);
        }
        if c.on("SMART_DISCORD_NOTIFY_ATTACKS") {
            if let Some(address) = self.webhook(c) {
                let _ = self.notes.try_send(Note::Discord(address, text.into(), false));
            }
        }
    }

    /// A message to the phone, whatever the settings for battles say.
    pub fn message(&self, text: &str) {
        if let Some(l) = lock(&self.line).as_ref().filter(|l| !l.telegram.chat.is_empty()) {
            let _ = self.notes.try_send(Note::Telegram(l.telegram.clone(), text.into()));
        }
    }

    /// Call it when the Discord address was changed: a test message shows at once whether it is right.
    pub fn discord_test(&self, c: &Config) {
        let address = c.text("SMART_DISCORD_WEBHOOK").trim().to_string();
        if address.is_empty() || std::mem::replace(&mut *lock(&self.tested), address.clone()) == address {
            return;
        }
        if let Some(address) = self.webhook(c) {
            let _ = self.notes.try_send(Note::Discord(address, "Clash Rekt Bot is connected to this channel.".into(), true));
            if !c.on("SMART_DISCORD_NOTIFY_ATTACKS") {
                say!("[REMOTE] Turn on \"Discord message after every attack\" to get a message after each battle");
            }
        }
    }
}
