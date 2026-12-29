//! The hooks in a made-up game. The tests share the logs folder, so those that read a file back have it for themselves.
use core3::testing::*;
use core3::{paths, points as p, Battle, Bot, Brain, Frame, Gate, Halt, Img};
use serde_json::{json, Value};
use smart::{economy, events, schedule, Links, Smart};
use std::sync::Arc;

fn brain() -> Smart {
    Smart::new(Box::new(|_, _, _| None))
}

/// Paint the storage bars this full, 0 to 1.
fn bars(s: &mut Img, fill: [f64; 3]) {
    let areas = [(p::LOOT_BAR_GOLD_REGION, [0u8, 200, 230]), (p::LOOT_BAR_ELIXIR_REGION, [230, 40, 230]), (p::LOOT_BAR_DARK_REGION, [100, 20, 80])];
    for ((x1, y1, x2, y2), colour) in areas {
        let i = areas.iter().position(|a| a.0 .1 == y1).unwrap();
        let from = x2 - ((x2 - x1) as f64 * fill[i]).round() as i32;
        for y in y1 - 4..y2 + 4 {
            for x in x1..x2 {
                let at = (y as usize * s.w + x as usize) * 3;
                s.d[at..at + 3].copy_from_slice(if x >= from { &colour } else { &[40, 40, 40] });
            }
        }
    }
}

fn village(fill: [f64; 3]) -> Img {
    let mut s = home();
    bars(&mut s, fill);
    s
}

fn game(screen: Img, settings: &[(&str, Value)]) -> (Arc<Fake>, Bot) {
    let fake = Fake::new(screen, |_, _| {});
    let b = bot(fake.clone(), settings);
    (fake, b)
}

fn on(keys: &[&'static str]) -> Vec<(&'static str, Value)> {
    keys.iter().map(|k| (*k, json!(true))).collect()
}

fn said(text: &str) -> bool {
    core3::log::recent(5000).iter().any(|l| l.contains(text))
}

#[test]
fn everything_is_off_until_switched_on() {
    let (fake, b) = game(village([1.0; 3]), &[]);
    let (s, f) = (brain(), b.grab().unwrap());
    assert!(!s.skip_base(&b, &f, [0, 0, 0], "x"));
    assert_eq!(s.at_home(&b, &f).unwrap(), None);
    assert_eq!(s.entry_point(&b, &f, (5, 6)), (5, 6));
    assert!(!s.heal(&b, &f, "attack_button") && !s.rescue(&b).unwrap());
    s.event(&b, "note", "text", json!({}), Some(&f));
    assert_eq!(schedule::gate(&b).unwrap(), None);
    assert!(fake.done().is_empty(), "{:?}", fake.done());
}

#[test]
fn a_broken_feature_does_not_stop_the_bot_but_stop_does() {
    let s = Smart::new(Box::new(|_, _, _| panic!("no red line today")));
    let (_, b) = game(home(), &[("SMART_BASE_READER", "redline".into()), ("SMART_RESCUE", true.into())]);
    let f = b.grab().unwrap();
    for _ in 0..3 {
        assert_eq!(s.entry_point(&b, &f, (5, 6)), (5, 6));
    }
    assert_eq!(core3::log::recent(5000).iter().filter(|l| l.contains("no red line today")).count(), 1, "said once a minute at most");
    let s = Smart::new(Box::new(|_, _, at| Some((at.0 + 1, at.1))));
    assert_eq!(s.entry_point(&b, &f, (5, 6)), (6, 6));
    b.ctl.stop();
    let (_, b) = game(home(), &on(&["SMART_ECON_IDLE_WHEN_FULL"]));
    b.vision.storage_fill(&f);
    b.ctl.stop();
    let f = Frame::new(village([1.0; 3]));
    assert_eq!(brain().storages_full(&b, &f), Err(Halt::Stopped), "Stop passes through");
}

#[test]
fn full_storages_change_what_a_base_is_worth() {
    let (_, b) = game(home(), &on(&["SMART_SPEND_AWARE"]));
    let s = brain();
    let see = |fill| { smart::spend::read_home(&b, &Frame::new(village(fill))); };
    let f = b.grab().unwrap();
    assert!(!s.skip_base(&b, &f, [0, 0, 0], "x"));
    see([1.0, 0.5, 0.5]);
    assert_eq!(smart::spend::full(&b), [true, false, false]);
    assert!(s.skip_base(&b, &f, [2_000_000, 399_999, 3_999], "x"));
    assert!(!s.skip_base(&b, &f, [0, 400_000, 0], "x") && !s.skip_base(&b, &f, [0, 0, 4_000], "x"));
    see([1.0, 1.0, 0.5]);
    assert!(s.skip_base(&b, &f, [2_000_000, 2_000_000, 100], "x"));
    // one more after 25 in a row
    assert_eq!((0..26).filter(|_| s.skip_base(&b, &f, [9, 9, 9], "x")).count(), 25);
    // with everything full there is never an attack
    see([1.0; 3]);
    assert!((0..60).all(|_| s.skip_base(&b, &f, [9_000_000, 9_000_000, 90_000], "x")));
}

#[test]
fn full_everywhere_plays_the_builder_base_then_rests() {
    let (fake, b) = game(village([1.0; 3]), &on(&["SMART_ECON_IDLE_WHEN_FULL", "BB_ATTACKS_ENABLED"]));
    let next = b.now() + 600.0;
    let s = brain().links(Links { builder_visit: Box::new(move |_| next), ..Default::default() });
    let f = b.grab().unwrap();
    assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::BuilderBase));
    let start = b.now();
    assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::Relaunch));
    let rested = b.now() - start;
    assert!((600.0..=661.0).contains(&rested), "until the next visit, not the whole 30 minutes: {rested}");
    assert!(fake.done().iter().any(|d| d.contains("force-stop")));
    assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::BuilderBase), "the visit is due now");
    economy::builder_base_unavailable(&b);
    let start = b.now();
    assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::Relaunch));
    assert!(b.now() - start >= 1800.0);
    // room again: nothing to do, and the next time it starts over
    assert_eq!(s.storages_full(&b, &Frame::new(village([0.5; 3]))).unwrap(), None);
    assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::BuilderBase));
}

#[test]
fn full_waits_for_walls_and_the_forge() {
    let (_, b) = game(village([1.0; 3]), &on(&["SMART_ECON_IDLE_WHEN_FULL"]));
    let s = brain().links(Links { craft_due: Box::new(|_| true), ..Default::default() });
    assert_eq!(s.storages_full(&b, &b.grab().unwrap()).unwrap(), None);
}

#[test]
fn full_accounts_take_turns_until_all_are_full() {
    for switch_on_full in [false, true] {
        let (_, b) = game(village([1.0; 3]), &on(&["SMART_ECON_IDLE_WHEN_FULL"]));
        let play = |name: &str| {
            b.set_account(Some(name));
            let mut c = (*b.cfg()).clone();
            for k in ["SMART_ECON_IDLE_WHEN_FULL", "MULTI_VILLAGE_ENABLED"] {
                c.set(k, true);
            }
            c.set("SWITCH_ON_LOOT_FULL", switch_on_full);
            b.set_cfg(c);
        };
        let s = brain().links(Links { accounts: Box::new(|_| vec!["one".into(), "two".into()]), ..Default::default() });
        let f = Frame::new(village([1.0; 3]));
        play("one");
        assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::SwitchAccount));
        play("two");
        assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::Relaunch), "every account is full: rest");
        assert_eq!(s.storages_full(&b, &f).unwrap(), Some(Gate::SwitchAccount), "then look at all of them again");
        // an hour later an account may have room again, unless accounts are switched because of full storages
        b.wait(3700.0).unwrap();
        play("one");
        let want = if switch_on_full { Gate::Relaunch } else { Gate::SwitchAccount };
        assert_eq!(s.storages_full(&b, &f).unwrap(), Some(want));
    }
}

#[test]
fn breaks_close_the_game_and_respect_stop() {
    let (fake, b) = game(home(), &[("SCHED_BREAKS_ENABLED", true.into()), ("SCHED_BREAK_EVERY_MIN", 40.into()), ("SCHED_BREAK_EVERY_MAX", 90.into()),
        ("SCHED_BREAK_LENGTH_MIN", 15.into()), ("SCHED_BREAK_LENGTH_MAX", 5.into())]);
    assert_eq!(schedule::gate(&b).unwrap(), None);
    b.wait(39.0 * 60.0).unwrap();
    assert_eq!(schedule::gate(&b).unwrap(), None);
    b.wait(52.0 * 60.0).unwrap();
    let start = b.now();
    assert_eq!(schedule::gate(&b).unwrap(), Some(Gate::Relaunch));
    assert!((300.0..=901.0).contains(&(b.now() - start)));
    assert!(fake.done().iter().any(|d| d.contains("force-stop")));
    assert_eq!(schedule::gate(&b).unwrap(), None);
    b.ctl.stop();
    assert_eq!(schedule::idle(&b, 1e6, "test"), Err(Halt::Stopped));
}

#[test]
fn outside_the_active_hours_it_waits_for_the_start() {
    use chrono::{Local, TimeZone, Timelike};
    let hour = Local.timestamp_opt(1_800_000_000, 0).unwrap().hour() as i64;
    let (_, b) = game(home(), &[("SCHED_ACTIVE_HOURS_ENABLED", true.into()), ("SCHED_START_HOUR", ((hour + 2) % 24).into()), ("SCHED_END_HOUR", ((hour + 5) % 24).into())]);
    assert_eq!(schedule::gate(&b).unwrap(), Some(Gate::Relaunch));
    let now = Local.timestamp_opt(b.now() as i64, 0).unwrap();
    assert_eq!((now.hour() as i64, now.minute()), ((hour + 2) % 24, 0));
    assert_eq!(schedule::gate(&b).unwrap(), None);
}

#[test]
fn a_lost_bot_closes_the_window_and_is_home() {
    // a window with a red cross; the tap on it brings the village back
    let mut s = plain([90, 90, 90]);
    for y in 100..160usize {
        for x in 1300..1360usize {
            let (dx, dy) = (x as i32 - 1330, y as i32 - 130);
            let white = (dx - dy).abs() < 5 || (dx + dy).abs() < 5;
            s.d[(y * 1600 + x) * 3..][..3].copy_from_slice(if white && dx.abs() < 22 { &[255, 255, 255] } else { &[20, 20, 220] });
        }
    }
    assert!(near(smart::lost::close_cross(&Frame::new(s.clone())).unwrap(), (1330, 130), 2));
    let fake = Fake::new(s, |s, what| if tapped(what).is_some_and(|at| near(at, (1330, 130), 10)) { s.screen = home() });
    let b = bot(fake.clone(), &on(&["SMART_RESCUE"]));
    assert!(!brain().rescue(&b).unwrap(), "the game is not in front: only a restart helps");
    let b = Bot::new(Arc::new(InFront(fake.clone())), b.ctl.clone(), vision(), (*b.cfg()).clone());
    assert!(brain().rescue(&b).unwrap());
    assert_eq!(fake.taps().len(), 1);
    // home without a move: something else is wrong
    assert!(!brain().rescue(&b).unwrap());
    // nothing to tap: Back, five times, then give up
    fake.scene.lock().unwrap().screen = plain([90, 90, 90]);
    let before = fake.done().len();
    assert!(!brain().rescue(&b).unwrap());
    assert_eq!(fake.done()[before..].iter().filter(|d| *d == "keyevent 4").count(), 5);
}

/// The made-up game with Clash of Clans in front.
struct InFront(Arc<Fake>);
impl core3::device::Device for InFront {
    fn screenshot(&self) -> core3::Res<Img> { self.0.screenshot() }
    fn input(&self, c: &str) -> core3::Res<()> { self.0.input(c) }
    fn shell(&self, c: &str) -> String {
        match c {
            c if c.starts_with("dumpsys window") => format!("mCurrentFocus=Window{{1 u0 {}/x}}", core3::PACKAGE),
            c if c.starts_with("dumpsys package") => "  versionName=17.1.2 \n".into(),
            c => self.0.shell(c),
        }
    }
    fn pinch(&self, a: [core3::Pt; 2], b: [core3::Pt; 2], n: i32) -> bool { self.0.pinch(a, b, n) }
    fn drag(&self, a: core3::Pt, b: core3::Pt, s: f64) -> bool { self.0.drag(a, b, s) }
    fn now(&self) -> f64 { self.0.now() }
    fn wait(&self, s: f64) { self.0.wait(s) }
}

#[test]
fn a_new_game_version_is_checked_once() {
    let mut menu = plain([70, 70, 70]);
    put(&mut menu, "army_button", (200, 840));
    let mut army = plain([70, 70, 70]);
    put(&mut army, "army_dropdown", (1000, 90));
    // the Battle button is missing on this screen: that is what the check has to find
    let fake = Fake::new(home(), move |s, what| {
        let Some(at) = tapped(what) else { return };
        let step = s.step;
        s.step = if near(at, p::HOME_ATTACK_BUTTON, 8) { 1 } else if step == 1 && near(at, (200, 840), 12) { 2 } else if near(at, p::HOME_ARMY_TAB_CLOSE, 8) { 0 } else { step };
        s.screen = [home(), menu.clone(), army.clone()][s.step].clone();
    });
    let b = bot(fake.clone(), &on(&["SMART_CANARY"]));
    let b = Bot::new(Arc::new(InFront(fake.clone())), b.ctl.clone(), vision(), (*b.cfg()).clone());
    assert_eq!(brain().at_home(&b, &b.grab().unwrap()).unwrap(), None);
    let state: Value = serde_json::from_slice(&std::fs::read(paths::data("logs/canary.json")).unwrap()).unwrap();
    assert_eq!(state["version"], "17.1.2");
    assert_eq!(state["failed"], json!(["battle_button", "army_bar"]));
    let report = std::fs::read_to_string(paths::data("logs/canary_report_17.1.2.txt")).unwrap();
    assert!(report.contains("OK  attack_button: 1.00") && report.contains("BROKEN battle_button") && report.contains("2 picture(s) need attention"), "{report}");
    let taps = fake.taps().len();
    b.wait(4000.0).unwrap();
    brain().at_home(&b, &b.grab().unwrap()).unwrap();
    assert_eq!(fake.taps().len(), taps, "the same version is not checked again");
}

fn battle(stars: usize, offered: [i64; 3], won: [i64; 3]) -> Battle {
    Battle { kind: "farm".into(), strategy: "edrag".into(), stars, won, offered, townhall: Some("th13".into()), ..Default::default() }
}

#[test]
fn learns_from_its_own_attacks() {
    let (_, b) = game(village([0.5; 3]), &on(&["SMART_LEDGER", "SMART_ECON_NEXT", "SMART_LEARN_LOG", "SMART_REPLAY"]));
    let s = brain();
    let f = b.grab().unwrap();
    // 24 poor and rich bases in turn, a win on each rich one; every search takes 5 seconds, every attack 200
    let mut skipped = 0;
    for i in 0..24i64 {
        b.wait(5.0).unwrap();
        let offer = if i % 2 == 0 { [100_000 + i, 100_000, 500] } else { [900_000 + i, 800_000, 5_000] };
        if s.skip_base(&b, &f, offer, "edrag") {
            assert_eq!(i % 2, 0, "only a poor base is skipped");
            skipped += 1;
            continue;
        }
        b.wait(195.0).unwrap();
        s.battle_ended(&b, &f, &battle(3, offer, [offer[0] + 200_000, offer[1] + 200_000, offer[2] + 500]));
    }
    assert!(skipped >= 1, "after 20 bases it knows what is worth an attack");
    assert!(said("Learning what bases offer here") && said("-> Next (1/15)") && said("Numbers add up"));
    // the bonus is missing: flagged, with a picture
    s.battle_ended(&b, &f, &battle(3, [500_000, 500_000, 1_000], [500_000, 700_000, 1_500]));
    let rows: Vec<Value> = std::fs::read_to_string(paths::data("logs/ledger.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let last = rows.iter().rfind(|r| r["type"] == "attack").unwrap();
    assert_eq!(last["flags"], json!(["gold: bonus of 200,000 is missing"]));
    assert!(paths::data("logs/ledger").join(last["screen"].as_str().unwrap()).is_file());
    let eco: Value = serde_json::from_slice(&std::fs::read(paths::data("logs/economy.json")).unwrap()).unwrap();
    assert_eq!(eco["offers"].as_array().unwrap().len(), 24);
    assert!((195.0..=205.0).contains(&eco["cycle"].as_f64().unwrap()), "{eco}");
    let report = economy::report(&b.cfg(), [false; 3]);
    assert!(report.contains("24 bases remembered"), "{report}");
    let all = smart::summary();
    assert!(all.contains("edrag vs th13:") && all.contains("League bonus per win: 200,000 gold, 200,000 elixir, 500 dark."), "{all}");
    // the attack log has the fields other versions wrote
    let line: Value = serde_json::from_str(std::fs::read_to_string(paths::data("logs/attacks.jsonl")).unwrap().lines().next().unwrap()).unwrap();
    let keys: Vec<&String> = line.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["at", "strategy", "stars", "gold", "elixir", "dark", "offer_gold", "offer_elixir", "offer_dark", "th"]);

    // an army that keeps failing against a Town Hall presses Next there
    let mut c = (*b.cfg()).clone();
    c.set("SMART_LEARN_SKIP", true);
    c.set("SMART_ECON_NEXT", false);
    b.set_cfg(c);
    let mut base = plain([60, 160, 110]);
    let picture = b.vision.group("townhall").iter().find(|(n, _)| n.starts_with("th13")).map(|(_, t)| t.img.clone()).unwrap();
    paint(&mut base, &picture, (780, 380));
    let base = Frame::new(base);
    assert!(!s.skip_base(&b, &base, [1, 2, 3], "giants"));
    for _ in 0..5 {
        s.battle_ended(&b, &f, &Battle { strategy: "giants".into(), ..battle(0, [1, 2, 3], [0, 0, 0]) });
    }
    assert!(s.skip_base(&b, &base, [1, 2, 3], "giants") && !s.skip_base(&b, &base, [1, 2, 3], "edrag"));
    assert_eq!((0..20).filter(|_| s.skip_base(&b, &base, [1, 2, 3], "giants")).count(), 14, "never searches forever");
    // other kinds of battle leave the farm's knowledge alone
    let before = std::fs::read_to_string(paths::data("logs/attacks.jsonl")).unwrap().len();
    s.battle_ended(&b, &f, &Battle { kind: "war".into(), ..battle(2, [0; 3], [0; 3]) });
    assert_eq!(std::fs::read_to_string(paths::data("logs/attacks.jsonl")).unwrap().len(), before);

    // the replay shows all of it
    s.event(&b, "wall", "Upgraded <3> walls", json!({}), None);
    let page = std::fs::read_to_string(events::latest().unwrap()).unwrap();
    assert!(page.contains("Attack - 3 star(s) with edrag") && page.contains("Upgraded &lt;3&gt; walls") && page.contains("0001_attack.jpg"));
    assert!(events::latest().unwrap().with_file_name("0001_attack.jpg").is_file());
}
