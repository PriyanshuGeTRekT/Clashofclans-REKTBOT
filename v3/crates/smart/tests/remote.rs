mod server;
use core3::{Config, Stats};
use serde_json::{json, Value};
use server::*;
use smart::remote::*;
use std::sync::{Arc, Mutex};

const TOKEN: &str = "123456:SECRET-token_x";

#[derive(Default)]
struct App {
    done: Mutex<Vec<String>>,
    cfg: Config,
}

impl Host for App {
    fn config(&self) -> Config {
        self.cfg.clone()
    }
    fn status(&self) -> Status {
        let stats = Stats { attacks: 3, gold: 1_234_567, ..Default::default() };
        Status { running: true, stats: Some(stats), now: 3661.0, ..Default::default() }
    }
    fn command(&self, what: Command) -> bool {
        self.done.lock().unwrap().push(format!("{what:?}"));
        what != Command::Recover
    }
    fn hold(&self, minutes: f64) {
        self.done.lock().unwrap().push(format!("hold {minutes}"));
    }
    fn screenshot(&self) -> Option<Vec<u8>> {
        Some(b"PNG-DATA".to_vec())
    }
    fn builder_accounts(&self) -> Vec<String> {
        vec!["first".into(), "second".into()]
    }
    fn builders(&self, account: &str) -> String {
        format!("builders of {account}")
    }
}

fn settings(list: &[(&str, Value)]) -> Config {
    let mut c = Config::default();
    list.iter().for_each(|(k, v)| c.set(k, v.clone()));
    c
}

/// A Telegram that hands out these updates once and then has nothing new.
fn telegram(updates: Value) -> Server {
    let left = Mutex::new(Some(updates));
    Server::start(move |q| {
        let result = if q.path.ends_with("getUpdates") { left.lock().unwrap().take().unwrap_or(json!([])) } else { json!(true) };
        (200, json!({"ok": true, "result": result}).to_string())
    })
}

fn message(id: i64, chat: i64, text: &str) -> Value {
    json!({"update_id": id, "message": {"chat": {"id": chat}, "text": text}})
}

fn start(s: &Server, app: Arc<App>, chat: &str) -> Arc<Remote> {
    core3::testing::use_repo();
    let r = Remote::with_servers(app, Servers { telegram: s.address.clone(), discord: vec![format!("{}/hook/", s.address)] });
    r.apply(&settings(&[("SMART_TELEGRAM_ENABLED", true.into()), ("SMART_TELEGRAM_TOKEN", TOKEN.into()), ("SMART_TELEGRAM_CHAT_ID", chat.into())]));
    r
}

fn decode(body: &str) -> String {
    let (mut out, mut b) = (vec![], body.bytes());
    while let Some(c) = b.next() {
        out.push(match c {
            b'+' => b' ',
            b'%' => u8::from_str_radix(&format!("{}{}", b.next().unwrap() as char, b.next().unwrap() as char), 16).unwrap(),
            c => c,
        });
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn obeys_only_its_chat() {
    let button = json!({"update_id": 9, "callback_query": {"id": "q", "data": "builders:0", "message": {"chat": {"id": 7}}}});
    let s = telegram(json!([message(1, 666, "/stop"), message(2, 7, "/pause@my_bot"), message(3, 7, "/backoff 12,5"), message(4, 7, "/status"),
        message(5, 7, "/builders"), message(6, 7, "/screenshot"), message(7, 7, "hello"), message(8, 7, "/recover"), button]));
    let app = Arc::new(App::default());
    let r = start(&s, app.clone(), "7");
    until("all answers", || s.requests("sendMessage").len() == 7 && s.requests("sendPhoto").len() == 1);
    assert_eq!(*app.done.lock().unwrap(), ["Pause", "hold 12.5", "Recover"], "the stranger is not obeyed");
    let said: Vec<String> = s.requests("sendMessage").iter().map(|q| decode(&q.body)).collect();
    assert!(said.iter().all(|m| m.starts_with("chat_id=7&")), "and not answered: {said:?}");
    assert!(said[2].contains("Bot is running.\nThis session: 3 attack(s) in 01:01:01, 1,234,567 gold"), "{said:?}");
    assert!(said[3].contains("inline_keyboard") && said[3].contains("second"));
    assert!(said[4].contains("/backoff 20") && said[5].contains("did not work") && said[6].contains("no longer there"));
    let photo = &s.requests("sendPhoto")[0];
    assert!(photo.body.contains("filename=\"screen.png\"") && photo.body.contains("PNG-DATA") && photo.body.contains("\r\n\r\n7\r\n"));
    // the messages are confirmed with the next question, and Telegram is asked to wait
    until("next question", || s.requests("getUpdates").len() >= 2);
    let ask = decode(&s.requests("getUpdates")[1].body);
    assert!(ask.contains("offset=10") && ask.contains("timeout=50"), "{ask}");
    assert!(r.connected());
    r.apply(&settings(&[]));
    assert!(!r.connected());
}

#[test]
fn tells_a_new_user_the_chat_id() {
    let s = telegram(json!([message(1, 42, "hi"), message(2, 42, "/stop")]));
    let app = Arc::new(App::default());
    let r = start(&s, app.clone(), "");
    until("answers", || s.requests("sendMessage").len() == 2);
    assert!(decode(&s.requests("sendMessage")[0].body).contains("Your chat id is 42."));
    assert!(app.done.lock().unwrap().is_empty() && !r.connected());
}

#[test]
fn a_wrong_token_is_not_asked_again_and_again_and_not_logged() {
    let s = Server::start(|q| (401, json!({"ok": false, "description": format!("Unauthorized {}", q.path)}).to_string()));
    let _r = start(&s, Arc::new(App::default()), "7");
    until("first question", || !s.requests("getUpdates").is_empty());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(s.requests("getUpdates").len(), 1);
    // nobody listens there: the error must not show the address
    let gone = Servers { telegram: "http://127.0.0.1:9".into(), discord: vec![] };
    let r = Remote::with_servers(Arc::new(App::default()), gone);
    r.apply(&settings(&[("SMART_TELEGRAM_ENABLED", true.into()), ("SMART_TELEGRAM_TOKEN", TOKEN.into())]));
    until("both errors", || core3::log::recent(5000).iter().filter(|l| l.contains("Telegram is not answering")).count() >= 2);
    assert!(!core3::log::recent(5000).iter().any(|l| l.contains("SECRET")));
}

#[test]
fn battle_news_goes_where_the_settings_say() {
    let s = Server::start(|q| if q.path.contains("getUpdates") { (200, json!({"ok": true, "result": []}).to_string()) } else { (204, String::new()) });
    let r = start(&s, Arc::new(App::default()), "7");
    let hook = format!("{}/hook/SECRET", s.address);
    r.tell(&settings(&[("SMART_DISCORD_WEBHOOK", hook.clone().into())]), "quiet");
    let c = settings(&[("SMART_DISCORD_WEBHOOK", hook.clone().into()), ("SMART_DISCORD_NOTIFY_ATTACKS", true.into())]);
    r.discord_test(&c);
    r.discord_test(&c);
    r.tell(&c, "Attack done");
    // an address that is no webhook gets nothing
    r.tell(&settings(&[("SMART_DISCORD_WEBHOOK", format!("{}/other", s.address).into()), ("SMART_DISCORD_NOTIFY_ATTACKS", true.into())]), "x");
    r.tell(&settings(&[("SMART_TELEGRAM_NOTIFY_ATTACKS", true.into())]), "to the phone");
    until("messages", || s.requests("sendMessage").len() == 1);
    let bodies: Vec<String> = s.requests("/hook/").iter().map(|q| q.body.clone()).collect();
    assert_eq!(bodies, [r#"{"content":"Clash Rekt Bot is connected to this channel."}"#, r#"{"content":"Attack done"}"#]);
    assert!(s.requests("/other").is_empty());
}
