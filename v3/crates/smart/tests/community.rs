//! One test: it works on the files of one installation, step after step.
mod server;
use core3::paths;
use serde_json::{json, Value};
use server::*;
use smart::community::{Community, State};
use std::sync::{Arc, Mutex};

#[test]
fn reports_battles_only_as_long_as_the_user_wants() {
    core3::testing::use_repo();
    let data = paths::data("");
    paths::set(&data.join("app"), &data);
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/old-stats.db"), paths::data("community-stats.sqlite3")).unwrap();
    let mode = Arc::new(Mutex::new("down"));
    let m = mode.clone();
    let s = Server::start(move |q| {
        let ids = || serde_json::from_str::<Value>(&q.body).unwrap()["events"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect::<Vec<_>>();
        match (*m.lock().unwrap(), q.path.as_str()) {
            ("down", _) => (503, "{}".into()),
            (_, "/api?action=heartbeat") => (200, json!({"ok": true}).to_string()),
            ("wrong", "/api?action=events") => (200, json!({"accepted": ["someone-else"]}).to_string()),
            (_, "/api?action=events") => (200, json!({"accepted": ids(), "expired": []}).to_string()),
            _ => (404, "{}".into()),
        }
    });
    let api = format!("{}/api", s.address);

    // the id, the token and the waiting reports of the older version
    let c = Community::with_server("3.0.0 <x>", || State::Paused, &api);
    assert!(c.enabled(), "on unless it was turned off");
    assert_eq!(c.waiting(), 40);
    let saved: Value = serde_json::from_slice(&std::fs::read(paths::data("community-stats.sqlite3.json")).unwrap()).unwrap();
    assert_eq!(saved["identity"]["installation_id"], "a1".repeat(16));
    assert!(s.seen.lock().unwrap().is_empty(), "nothing is sent before start");

    // a battle with misread loot is left out
    c.record(1_800_000_000.0, [100_000_001, 0, 0]);
    assert_eq!(c.waiting(), 40);
    c.record(1_800_000_000.0, [600_000, 500_000, 6_000]);
    assert_eq!(c.waiting(), 41);

    // the server is down: everything stays
    c.start();
    until("first try", || !s.requests("heartbeat").is_empty());
    assert_eq!(c.waiting(), 41);
    let q = &s.requests("heartbeat")[0];
    assert_eq!(serde_json::from_str::<Value>(&q.body).unwrap(), json!({"state": "paused", "version": "3.0.0 x"}));
    let head = q.head.to_lowercase();
    assert!(head.contains(&format!("x-installation-id: {}", "a1".repeat(16))) && head.contains(&format!("x-installation-token: {}", "b2".repeat(32))));
    assert!(head.contains("user-agent: clashrekt-communitystats/1"));

    // an answer about other reports removes nothing
    *mode.lock().unwrap() = "wrong";
    let two = Community::with_server("3", || State::Running, &api);
    two.start();
    until("wrong answer", || !s.requests("events").is_empty());
    assert_eq!(two.waiting(), 41);

    // the same reports go again with the same ids, and then they are done
    let first: Value = serde_json::from_str(&s.requests("events")[0].body).unwrap();
    *mode.lock().unwrap() = "good";
    let three = Community::with_server("3", || State::Running, &api);
    three.start();
    until("sent", || three.waiting() == 0);
    let last: Value = serde_json::from_str(&s.requests("events").last().unwrap().body).unwrap();
    assert_eq!(first, last);
    let mine = &last["events"][40];
    assert_eq!((&mine["at"], &mine["attacks"], &mine["gold"], &mine["elixir"], &mine["dark"]),
        (&json!(1_800_000_000), &json!(1), &json!(600_000), &json!(500_000), &json!(6_000)));
    assert_eq!(mine["id"].as_str().unwrap().len(), 36);

    // off: nothing is kept, nothing is sent, also after a restart of the app
    two.record(1_800_000_100.0, [1, 1, 1]);
    two.set_enabled(false).unwrap();
    assert_eq!(two.waiting(), 0);
    two.record(1_800_000_200.0, [1, 1, 1]);
    let after = Community::with_server("3", || State::Running, &api);
    assert!(!after.enabled() && after.waiting() == 0);
    let sent = s.seen.lock().unwrap().len();
    after.start();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(s.seen.lock().unwrap().len(), sent);
    std::fs::write(paths::data("community-stats.json"), "{ brok").unwrap();
    assert!(!Community::with_server("3", || State::Idle, &api).enabled(), "a damaged choice is not a yes");
    // the token never reaches the log
    assert!(!core3::log::recent(5000).iter().any(|l| l.contains(&"b2".repeat(32))));

    // a new installation gets its id once, and only when it is on
    for f in ["community-stats.json", "community-stats.sqlite3", "community-stats.sqlite3.json"] {
        std::fs::remove_file(paths::data(f)).unwrap();
    }
    let s = Server::start(|q| (200, if q.path.contains("register") { json!({"installation_id": "0f".repeat(16), "token": "c3".repeat(32)}) } else { json!({}) }.to_string()));
    let c = Community::with_server("3", || State::Idle, &s.address);
    c.start();
    c.start();
    until("registered", || !s.requests("heartbeat").is_empty());
    assert_eq!(s.requests("register").len(), 1);
    assert_eq!(s.requests("register")[0].body, r#"{"version":"3"}"#);
    c.set_enabled(false).unwrap();
}
