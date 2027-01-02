//! The connection to the website, against a small server on this computer.
mod server;

use serde_json::{json, Value};
use server::{until, Server};
use smart::cloud::{Cloud, Desk, Order};
use smart::remote::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Bot {
    orders: Mutex<Vec<(Order, bool)>>,
    looked: AtomicBool,
    pictures: AtomicU64,
}

impl Desk for Bot {
    fn state(&self, spend: bool) -> Value {
        json!({ "phase": "running", "spend": spend })
    }
    fn battles(&self, since: f64) -> Vec<Value> {
        static LATER: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() + 50.0);
        [1000.0, *LATER].iter().filter(|t| **t > since).map(|t| json!({ "at": t, "stars": 2 })).collect()
    }
    fn look(&self, on: bool) {
        self.looked.store(on, SeqCst);
    }
    fn picture(&self, _known: u64) -> Option<(u64, Vec<u8>)> {
        self.pictures.fetch_add(1, SeqCst);
        Some((7, vec![0xff, 0xd8, 0xff, 0]))
    }
    fn obey(&self, o: &Order, spend: bool) -> Result<(), String> {
        self.orders.lock().unwrap().push((o.clone(), spend));
        if matches!(o, Order::Job { .. }) { Err("no".into()) } else { Ok(()) }
    }
    fn changed(&self) {}
}

#[derive(Default)]
struct Site {
    /// the owner entered the code
    yes: bool,
    removed: bool,
    /// the next answer to the bot
    next: Option<Value>,
    expired: bool,
}

fn body(r: &server::Request) -> Value {
    serde_json::from_str(&r.body).unwrap()
}

#[test]
fn one_connection_from_the_code_to_the_end() {
    let dir = std::env::temp_dir().join(format!("crb-cloud-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    core3::paths::set(&dir, &dir);
    let bot = Arc::new(Bot::default());

    // no website: nothing is shown, nothing is asked
    std::env::set_var("CRB_SITE", "");
    let c = Cloud::new(bot.clone(), "3.0.0", None);
    assert!(c.show().is_null() && c.connect().is_err() && c.page().is_none());

    // a website that does not answer: the reason stays in the window, and the next try starts anew
    std::env::set_var("CRB_SITE", "http://127.0.0.1:1");
    let c = Cloud::new(bot.clone(), "3.0.0", None);
    assert!(c.connect().is_err());
    assert_eq!((c.show()["state"].as_str(), c.show()["note"].as_str()), (Some("off"), Some("The website cannot be reached. The log says why.")));
    assert!(core3::log::since(0).0.iter().any(|l| l.contains("No code from http://127.0.0.1:1 (connection problem")));

    let site = Arc::new(Mutex::new(Site::default()));
    let (at, own) = (site.clone(), Arc::new(Mutex::new(String::new())));
    let address = own.clone();
    let s = Server::start(move |r| {
        let mut x = at.lock().unwrap();
        let v = match r.path.as_str() {
            "/api/bot/pair" => json!({ "code": "BCDF-2345", "secret": "sss", "url": format!("{}/link?code=BCDF2345", address.lock().unwrap()), "minutes": 15, "every": 1 }),
            "/api/bot/pair/claim" if x.expired => return (410, json!({ "error": "expired" }).to_string()),
            "/api/bot/pair/claim" if x.yes => json!({ "token": "crb_test", "id": "d1", "account": "Someone" }),
            "/api/bot/pair/claim" => json!({ "waiting": true }),
            "/api/bot/sync" if x.removed => return (401, json!({ "error": "unknown_key" }).to_string()),
            "/api/bot/sync" => match x.next.take() {
                Some(v) => v,
                None => return (204, String::new()),
            },
            _ => json!({ "ok": true }),
        };
        (200, v.to_string())
    });
    *own.lock().unwrap() = s.address.clone();
    std::env::set_var("CRB_SITE", format!("{}/", s.address));

    // a code that nobody enters
    site.lock().unwrap().expired = true;
    let c = Cloud::new(bot.clone(), "3.0.0", Some("second"));
    assert_eq!(c.show()["state"], "off");
    c.connect().unwrap();
    until("the code is too old", || c.show()["state"] == "off");
    assert!(c.show()["note"].as_str().unwrap().contains("too old"));
    site.lock().unwrap().expired = false;

    // a code, and yes on the website
    c.connect().unwrap();
    let v = c.show();
    assert_eq!((v["state"].as_str(), v["code"].as_str()), (Some("waiting"), Some("BCDF-2345")));
    assert_eq!(c.page().unwrap(), format!("{}/link?code=BCDF2345", s.address));
    c.connect().unwrap(); // a second click asks for no second code
    assert_eq!(s.requests("/pair").iter().filter(|r| r.path == "/api/bot/pair").count(), 2);
    let first = body(&s.requests("/api/bot/pair")[0]);
    assert!(first["name"].as_str().unwrap().ends_with(", second") && first["version"] == "3.0.0");
    site.lock().unwrap().yes = true;
    until("connected", || c.show()["state"] == "on" && !s.requests("/sync").is_empty());
    assert_eq!(c.show()["account"], "Someone");
    assert!(!c.show().to_string().contains("crb_test"));
    let r = &s.requests("/sync")[0];
    assert!(r.head.to_lowercase().contains("authorization: bearer crb_test"));
    let b = body(r);
    assert_eq!((b["state"]["phase"].as_str(), b["state"]["control"].as_bool(), b["log"].as_array().unwrap().len()), (Some("running"), Some(true), 0));
    // only battles after the connection, and each one once
    assert_eq!(b["battles"].as_array().unwrap().len(), 1);
    until("the next round", || s.requests("/sync").len() > 1);
    assert!(body(&s.requests("/sync")[1])["battles"].as_array().unwrap().is_empty());

    // orders, the log and the picture
    let order = |id: &str, kind: &str, args: Value| json!({ "id": id, "kind": kind, "args": args });
    core3::say!("[TEST] a line for the website");
    site.lock().unwrap().next = Some(json!({ "watched": true, "live": true, "commands": [order("1", "pause", Value::Null), order("1", "pause", Value::Null), order("2", "hold", json!({ "minutes": 1e9 })),
        order("3", "job", json!({ "id": "walls", "on": true })), order("4", "run", json!({ "program": "x" })), order("5", "job", json!({ "id": "walls" }))] }));
    until("the answers", || s.requests("/sync").iter().any(|r| !body(r)["done"].as_array().unwrap().is_empty()));
    let r = s.requests("/sync").iter().map(body).find(|b| !b["done"].as_array().unwrap().is_empty()).unwrap();
    let ok: Vec<_> = r["done"].as_array().unwrap().iter().map(|d| (d["id"].as_str().unwrap().to_string(), d["ok"] == true)).collect();
    assert_eq!(ok, [("1", true), ("2", true), ("3", false), ("4", false), ("5", false)].map(|(a, b)| (a.to_string(), b)));
    assert_eq!(*bot.orders.lock().unwrap(), [(Order::Do(Command::Pause), false), (Order::Hold(1440.0), false), (Order::Job { id: "walls".into(), on: true }, false)]);
    assert!(r["log"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().contains("a line for the website")));
    until("the picture", || !s.requests("/picture").is_empty());

    // control switched off at the computer
    c.allow(Some(false), Some(true));
    bot.orders.lock().unwrap().clear();
    until("the website knows", || s.requests("/sync").last().is_some_and(|r| body(r)["state"]["control"] == false && body(r)["state"]["spend"] == true));
    site.lock().unwrap().next = Some(json!({ "commands": [order("9", "stop", Value::Null)] }));
    until("refused", || s.requests("/sync").iter().any(|r| body(r)["done"][0]["id"] == "9" && body(r)["done"][0]["ok"] == false));
    assert!(bot.orders.lock().unwrap().is_empty() && !bot.looked.load(SeqCst));

    // it goes on after a restart of the program, but never with another website
    let kept = std::fs::read_to_string(dir.join("website.json")).unwrap();
    assert!(kept.contains("crb_test"));
    let again = Cloud::new(bot.clone(), "3.0.0", None);
    assert_eq!((again.show()["state"].as_str(), again.show()["control"].as_bool(), again.show()["spend"].as_bool()), (Some("on"), Some(false), Some(true)));

    // removed on the website
    site.lock().unwrap().removed = true;
    until("off", || c.show()["state"] == "off");
    assert!(c.show()["note"].as_str().unwrap().contains("removed") && c.show()["spend"] == false);
    assert!(!std::fs::read_to_string(dir.join("website.json")).unwrap().contains("crb_test"));

    // connected again and cut here
    *site.lock().unwrap() = Site { yes: true, ..Default::default() };
    c.connect().unwrap();
    until("connected again", || c.show()["state"] == "on");
    c.leave();
    until("goodbye", || !s.requests("/leave").is_empty());
    assert_eq!(c.show()["state"], "off");
    let n = { std::thread::sleep(std::time::Duration::from_millis(1200)); s.requests("/sync").len() };
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert_eq!(s.requests("/sync").len(), n);
    let _ = std::fs::remove_dir_all(&dir);
}
