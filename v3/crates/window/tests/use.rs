//! Uses the window like a person: clicks, types, presses keys.
mod common;
use common::{open, Look, Test};
use serde_json::{json, Value};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use window::made::App;
use window::slint;

fn app(t: &Test) -> App<'_> {
    t.v.ui.global::<App>()
}

fn act(t: &Test, what: &str, arg: &str) {
    app(t).invoke_act(what.into(), arg.into());
    t.settle();
}

/// What was asked last with this question.
fn asked(t: &Test, what: &str) -> Value {
    t.p.log.borrow().iter().rev().find(|a| a.0 == what).map(|a| a.1.clone()).unwrap_or_default()
}

fn typed(t: &Test, key: &str, text: &str) {
    app(t).invoke_typed(format!("={key}").into(), text.into());
    app(t).invoke_enter(key.into(), text.into());
    t.settle();
}

fn count(t: &Test, what: &str) -> usize {
    t.p.log.borrow().iter().filter(|a| a.0 == what).count()
}

fn row(t: &Test, key: &str) -> window::made::Row {
    app(t).get_options_of_job().iter().find(|r| r.key == key).unwrap_or_else(|| panic!("{key} is not shown"))
}

#[test]
fn numbers_are_typed_and_stepped() {
    let t = open(&Look::default());
    t.ctrl("2");
    assert_eq!(app(&t).get_job(), "attack");
    let a = app(&t);
    typed(&t, "ATTACK_MIN_GOLD", "1.2m");
    t.settle();
    assert_eq!(asked(&t, "set")["values"], json!({ "ATTACK_MIN_GOLD": 1200000 }));
    assert_eq!(row(&t, "ATTACK_MIN_GOLD").text, "1,200,000");
    let before = count(&t, "set");
    typed(&t, "ATTACK_MIN_GOLD", "nonsense");
    typed(&t, "ATTACK_MIN_GOLD", "1200k");
    t.settle();
    assert_eq!(count(&t, "set"), before, "nothing new to save");
    // three clicks on + are saved once
    for _ in 0..3 {
        a.invoke_step("ATTACK_MIN_ELIXIR".into(), 1);
    }
    t.settle();
    let shown = row(&t, "ATTACK_MIN_ELIXIR").text;
    assert_ne!(shown, "400,000");
    assert_eq!(count(&t, "set"), before);
    t.wait(650);
    assert_eq!(count(&t, "set"), before + 1);
    assert_eq!(row(&t, "ATTACK_MIN_ELIXIR").text, shown);
    // going to another page saves at once
    a.invoke_step("ATTACK_MIN_ELIXIR".into(), -1);
    t.ctrl("1");
    assert_eq!(count(&t, "set"), before + 2);
}

#[test]
fn a_number_is_typed_with_the_keyboard() {
    let t = open(&Look::default());
    t.ctrl("2");
    let y = find_field(&t);
    t.click(1085.0, y);
    t.ctrl("a");
    t.write("750k");
    t.key(Key::Return);
    assert_eq!(asked(&t, "set")["values"], json!({ "ATTACK_MIN_GOLD": 750000 }));
    t.save("use-typed");
    // typed, not confirmed, then another job is opened: it is saved there and nowhere else
    t.click(1085.0, y);
    t.ctrl("a");
    t.write("333");
    act(&t, "job", "ranked");
    t.picture();
    t.settle();
    t.click(1045.0, 30.0);
    assert_eq!(asked(&t, "set")["values"], json!({ "ATTACK_MIN_GOLD": 333 }));
    assert_eq!(count(&t, "set"), 2);
    // the keys of the window work again
    t.ctrl("5");
    assert_eq!(app(&t).get_page(), "settings");
}

/// The line of "Minimum gold": where a click changes the focus border.
fn find_field(t: &Test) -> f32 {
    (664..712).step_by(4).map(|y| y as f32).find(|y| {
        let before = t.picture();
        t.click(1085.0, *y);
        t.picture().d != before.d
    }).expect("the field")
}

#[test]
fn plans_focus_and_switches() {
    let t = open(&Look { phase: "running", ..Default::default() });
    t.ctrl("2");
    act(&t, "plan", "lootmax");
    assert_eq!(asked(&t, "set")["values"], json!({ "LOOTMAX_ENABLED": true }));
    assert!(app(&t).get_plans().row_data(0).unwrap().on);
    act(&t, "plan", "dragon");
    assert_eq!(asked(&t, "set")["values"], json!({ "LOOTMAX_ENABLED": false, "SELECTED_ATTACK_STRATEGY": "dragon" }));
    assert_eq!(app(&t).get_toast(), "Saved. Counts from the next round");
    act(&t, "focus", "donate");
    assert_eq!(app(&t).get_focus(), "Only donations");
    assert!(app(&t).get_groups().row_data(0).unwrap().jobs.row_data(0).unwrap().away, "attacks wait");
    t.save("use-focus");
    act(&t, "focus", "all");
    app(&t).invoke_toggle("COLLECT_RESOURCES".into(), false);
    t.settle();
    assert_eq!(asked(&t, "set")["values"], json!({ "COLLECT_RESOURCES": false }));
}

#[test]
fn lists_to_choose_from() {
    let t = open(&Look { advanced: true, accounts: true, ..Default::default() });
    t.ctrl("2");
    act(&t, "job", "buildings");
    act(&t, "pick", "UPGRADE_PICK_BUILDINGS");
    assert_eq!(app(&t).get_dialog(), "pick");
    act(&t, "tile", "Archer Queen");
    act(&t, "tile", "Cannon");
    t.save("use-pick");
    app(&t).invoke_typed("tiles".into(), "tower 1".into());
    assert_eq!(app(&t).get_tiles().row_data(0).unwrap().tiles.row_count(), 10, "Tower 10 to 19");
    app(&t).invoke_typed("other".into(), "Something new".into());
    act(&t, "yes", "");
    assert_eq!(asked(&t, "set")["values"], json!({ "UPGRADE_PICK_BUILDINGS": "Archer Queen, Cannon, Something new" }));
    assert_eq!(app(&t).get_dialog(), "");
    // the settings of one account
    app(&t).invoke_choose("account".into(), 2);
    t.settle();
    assert_eq!(app(&t).get_account(), "Second");
    act(&t, "job", "attack");
    assert!(row(&t, "ATTACK_MIN_GOLD").own);
    t.save("use-own");
    app(&t).invoke_toggle("COLLECT_RESOURCES".into(), false);
    t.settle();
    assert_eq!(asked(&t, "set")["account"], "Second");
    t.ctrl("1");
    t.ctrl("2");
    assert_eq!(app(&t).get_account(), "", "the other pages are about the main settings");
}

#[test]
fn dialogs_and_accounts() {
    let t = open(&Look { theme: "light", accounts: true, ..Default::default() });
    t.ctrl("3");
    act(&t, "rename", "Mini");
    app(&t).invoke_typed("dialog".into(), "Small one".into());
    t.save("use-rename");
    act(&t, "yes", "");
    t.picture();
    assert_eq!(asked(&t, "rename"), json!({ "from": "Mini", "to": "Small one" }));
    act(&t, "forget", "");
    t.save("use-forget");
    t.key(Key::Escape);
    assert_eq!(app(&t).get_dialog(), "", "Esc closes it");
    act(&t, "forget", "");
    t.picture();
    t.key(Key::Return);
    assert_eq!(app(&t).get_dialog(), "", "Enter is on Cancel");
    assert_eq!(count(&t, "forget"), 0);
}

#[test]
fn accounts_in_order() {
    let t = open(&Look { accounts: true, ..Default::default() });
    t.ctrl("3");
    act(&t, "down", "0");
    app(&t).invoke_toggle("play:2".into(), true);
    t.settle();
    assert_eq!(asked(&t, "order"), json!({ "accounts": [["Second", true], ["Main", true], ["Mini", true]] }));
}

#[test]
fn a_goal_in_own_words() {
    let t = open(&Look::default());
    t.ctrl("5");
    act(&t, "goal", "at least 5k dark, stop after 3 hours");
    t.save("use-goal");
    assert_eq!(app(&t).get_dialog(), "goal");
    act(&t, "yes", "");
    assert_eq!(asked(&t, "set")["values"]["ATTACK_MIN_DARK"], 5000);
}

#[test]
fn keys_start_and_stop() {
    let t = open(&Look::default());
    t.key(Key::F5);
    assert_eq!((count(&t, "start"), app(&t).get_phase().to_string()), (1, "stopped".into()), "the start was refused");
    assert_eq!(app(&t).get_toast(), "The emulator does not answer");
    t.v.event(&json!(["state", { "phase": "running", "doing": { "text": "Looking for a base", "args": [] } }]).to_string());
    assert_eq!(app(&t).get_headline(), "Looking for a base");
    t.key(Key::F6);
    assert_eq!(count(&t, "pause"), 1);
    t.key(Key::F7);
    assert_eq!(count(&t, "stop"), 1);
    t.ctrl("+");
    assert_eq!(asked(&t, "prefs"), json!({ "scale": 1.15 }));
}

#[test]
fn the_log() {
    let t = open(&Look { theme: "light", phase: "running", ..Default::default() });
    t.ctrl("4");
    act(&t, "tab", "log");
    assert_eq!(app(&t).get_log().row_count(), 60);
    t.v.event(&json!(["log", "12:59:59 [HOME]A new line"]).to_string());
    assert_eq!(app(&t).get_log().row_count(), 61);
    t.settle();
    t.save("use-log");
    app(&t).invoke_choose("filter".into(), 3);
    assert_eq!(app(&t).get_log().row_count(), 12);
    app(&t).invoke_typed("look".into(), "ARMY".into());
    act(&t, "copylog", "");
    assert_eq!(common::CLIPBOARD.with(|c| c.borrow().clone()).lines().count(), 12);
}

#[test]
fn the_first_start() {
    let t = open(&Look { theme: "light", welcome: true, ..Default::default() });
    t.save("use-welcome1");
    act(&t, "step", "1");
    act(&t, "find", "");
    t.save("use-welcome2a");
    act(&t, "use", "127.0.0.1:21503");
    assert_eq!(asked(&t, "set")["values"], json!({ "EMULATOR_SELECTION": "memu", "EMULATOR_IP": "127.0.0.1", "EMULATOR_PORT": "21503" }));
    assert_eq!(app(&t).get_checks().row_count(), 4);
    t.save("use-welcome2");
    act(&t, "step", "1");
    t.save("use-welcome3");
    act(&t, "step", "1");
    assert_eq!(asked(&t, "prefs"), json!({ "welcomed": true }));
    assert_eq!(app(&t).get_page(), "home");
}

/// Pictures of the game are only asked for while they are shown.
#[test]
fn the_live_picture_is_a_choice() {
    let t = open(&Look { phase: "running", ..Default::default() });
    let plain = t.picture();
    act(&t, "live", "");
    assert_eq!(asked(&t, "visible"), json!({ "on": true, "live": true }));
    t.wait(1100);
    assert!(app(&t).get_has_live());
    assert_ne!(t.picture().d, plain.d);
    t.ctrl("2");
    assert_eq!(asked(&t, "visible")["live"], false);
    t.ctrl("1");
    assert_eq!(asked(&t, "visible")["live"], true);
    act(&t, "live", "");
    assert_eq!(asked(&t, "visible")["live"], false);
}

#[test]
fn a_number_is_dragged() {
    let t = open(&Look::default());
    t.ctrl("2");
    let y = find_field(&t);
    let before = count(&t, "set");
    t.click(915.0, y); // the middle of the line
    assert_eq!(row(&t, "ATTACK_MIN_GOLD").text, "1,000,000");
    assert_eq!(count(&t, "set"), before);
    t.wait(650);
    assert_eq!(count(&t, "set"), before + 1);
    assert_eq!(asked(&t, "set")["values"], json!({ "ATTACK_MIN_GOLD": 1000000 }));
}

/// The village of the page is the one that fits, and is let go on the other pages.
#[test]
fn the_village_changes() {
    let t = open(&Look { phase: "running", ..Default::default() });
    let shown = |t: &Test| [app(t).get_scene0(), app(t).get_scene1()].map(|i| i.size().width);
    assert_eq!(shown(&t), [1180, 0]);
    t.ctrl("3");
    assert_eq!(shown(&t), [0, 0]);
    t.ctrl("1");
    assert_eq!(shown(&t).iter().sum::<u32>(), 1180);
}

#[test]
fn hidden_it_is_quiet() {
    let t = open(&Look { phase: "running", ..Default::default() });
    t.v.visible(false);
    assert_eq!(asked(&t, "visible"), json!({ "on": false, "live": false }));
    let clock = app(&t).get_clock();
    t.wait(1200);
    assert_eq!(app(&t).get_clock(), clock, "the clock stands");
    t.v.visible(true);
    assert_ne!(app(&t).get_clock(), clock);
}

#[test]
fn another_language() {
    let t = open(&Look::default());
    t.ctrl("5");
    app(&t).invoke_options("p:language".into());
    let i = app(&t).get_choices().iter().position(|c| c == "Deutsch").unwrap();
    app(&t).invoke_choose("p:language".into(), i as i32);
    t.settle();
    assert_eq!(asked(&t, "prefs"), json!({ "language": "de" }));
    let home = common::words("de")["Settings"].as_str().unwrap().to_string();
    assert!(app(&t).get_pages().iter().any(|p| p.title == home));
}

#[test]
fn the_website() {
    let t = open(&Look { size: (900, 1700), ..Default::default() });
    t.ctrl("5");
    assert_eq!(app(&t).get_site(), ""); // there is none: nothing about it
    let tell = |v: Value| {
        t.v.event(&json!(["state", { "site": v }]).to_string());
        t.settle();
    };
    tell(json!({ "state": "off", "code": "", "url": "", "account": null, "control": true, "spend": false, "note": "The code is too old. Get a new one." }));
    assert!(app(&t).get_site_note().contains("too old"));
    t.save("site-off");
    act(&t, "site", "connect");
    assert_eq!(asked(&t, "site"), json!({ "do": "connect" }));
    tell(json!({ "state": "waiting", "code": "BCDF-2345", "url": "https://example.com/link", "account": null, "control": true, "spend": false, "note": "" }));
    assert_eq!((app(&t).get_site_code().as_str(), app(&t).get_site_note().as_str()), ("BCDF-2345", ""));
    act(&t, "copycode", "");
    assert_eq!(common::CLIPBOARD.with(|c| c.borrow().clone()), "BCDF-2345");
    act(&t, "open", "site");
    assert_eq!(asked(&t, "open"), json!({ "what": "site" }));
    t.save("site-waiting");
    tell(json!({ "state": "on", "code": "", "url": "", "account": "Someone", "control": true, "spend": false, "note": "" }));
    assert!(app(&t).get_site_text().contains("Someone"));
    assert_eq!(slint::Model::row_count(&app(&t).get_site_options()), 2);
    app(&t).invoke_toggle("site:spend".into(), true);
    assert_eq!(asked(&t, "site"), json!({ "do": "spend", "on": true }));
    t.settle();
    tell(json!({ "state": "on", "code": "", "url": "", "account": "Someone", "control": true, "spend": true, "note": "" }));
    t.save("site-on");
    tell(json!({ "state": "silent", "code": "", "url": "", "account": "Someone", "control": false, "spend": false, "note": "" }));
    assert_eq!(slint::Model::row_count(&app(&t).get_site_options()), 1);
    act(&t, "site", "leave");
    assert_eq!(asked(&t, "site"), json!({ "do": "leave" }));
}
