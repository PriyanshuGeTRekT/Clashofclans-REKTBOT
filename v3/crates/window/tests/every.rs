//! Every control of every page, used with the mouse: whatever is on a page must do something.
mod common;
use common::{open, Look, Test};
use slint::{ComponentHandle, Model};
use std::collections::BTreeSet;
use window::made::{App, Row};
use window::slint;

fn app(t: &Test) -> App<'_> {
    t.v.ui.global::<App>()
}

/// The settings that were saved, and the windows that were opened, since this point of the log.
fn done(t: &Test, from: usize) -> BTreeSet<String> {
    t.p.log.borrow()[from..].iter().flat_map(|(what, body)| match what.as_str() {
        "set" => body["values"].as_object().unwrap().keys().cloned().collect(),
        "prefs" => body.as_object().unwrap().keys().map(|k| format!("p:{k}")).collect(),
        "list" => vec![body["key"].as_str().unwrap().to_string()],
        "community" | "daily" => vec![what.clone()],
        "site" => vec![format!("site:{}", body["do"].as_str().unwrap())],
        _ => vec![],
    }).collect()
}

/// Click up the page where the controls stand, and use what opens. From the end: a switch further up can take lines away.
fn sweep(t: &Test, columns: &[f32], height: u32) -> BTreeSet<String> {
    let from = t.p.log.borrow().len();
    let page = app(t).get_page();
    for &x in columns {
        for y in (110..height - 10).step_by(11).rev().map(|y| y as f32) {
            app(t).invoke_options("nothing".into());
            if page == "settings" {
                as_before(t);
            }
            t.click(x, y);
            if app(t).get_choices().row_count() > 0 {
                // a list opened: take its last entry with the keyboard
                t.key(slint::platform::Key::End);
                t.key(slint::platform::Key::Return);
            }
            if app(t).get_dialog() != "" {
                t.act("close", "");
            }
            t.key("7");
            t.key(slint::platform::Key::Return);
            if app(t).get_find() != "" {
                app(t).invoke_typed("find".into(), "".into());
                t.settle();
            }
            if app(t).get_page() != page {
                t.act("go", &page);
            }
        }
        t.wait(620);
    }
    done(t, from)
}

/// The look and the connection to the website, which a click on this page may have changed.
fn as_before(t: &Test) {
    for (k, v) in [("scale", 1), ("language", 0), ("theme", 2)] {
        app(t).invoke_options(format!("p:{k}").into());
        if app(t).get_choice() != v {
            app(t).invoke_choose(format!("p:{k}").into(), v);
        }
    }
    app(t).invoke_options("nothing".into());
    t.v.event(&serde_json::json!(["state", { "site": { "state": "on", "code": "", "url": "", "account": "Someone", "control": true, "spend": false, "note": "" } }]).to_string());
    t.settle();
}

fn keys(rows: impl IntoIterator<Item = Row>) -> BTreeSet<String> {
    rows.into_iter().filter(|r| matches!(r.kind.as_str(), "switch" | "select" | "number" | "text" | "secret" | "pick")).map(|r| r.key.to_string()).collect()
}

#[test]
fn every_option_of_every_job() {
    let height = 3600;
    let t = open(&Look { advanced: true, accounts: true, size: (1180, height), ..Default::default() });
    t.ctrl("2");
    let jobs: Vec<_> = app(&t).get_groups().iter().flat_map(|g| g.jobs.iter().collect::<Vec<_>>()).collect();
    let mut missed = vec![];
    for j in &jobs {
        t.act("job", &j.id);
        if !j.master.is_empty() {
            app(&t).invoke_toggle(j.master.clone(), true);
            t.settle();
        }
        let mut shown = keys(app(&t).get_options_of_job().iter());
        let mut used = sweep(&t, &[900.0], height); // some lines go when another switch is on
        // what depends on a switch shows when it is on: everything is switched on first
        for _ in 0..3 {
            for r in app(&t).get_options_of_job().iter().filter(|r| r.kind == "switch" && !r.on).collect::<Vec<_>>() {
                app(&t).invoke_toggle(r.key, true);
                t.settle();
            }
            shown.extend(keys(app(&t).get_options_of_job().iter()));
        }
        // the switches at the end: a click on one may take lines away
        used.extend(sweep(&t, &[900.0], height));
        t.act("job", &j.id);
        used.extend(sweep(&t, &[1122.0], height));
        for r in app(&t).get_options_of_job().iter().filter(|r| r.kind == "switch" && !r.on).collect::<Vec<_>>() {
            app(&t).invoke_toggle(r.key, true);
            t.settle();
        }
        used.extend(sweep(&t, &[1085.0, 1122.0], height));
        shown.difference(&used).for_each(|k| missed.push(format!("{}: {k}", j.id)));
    }
    assert!(missed.is_empty(), "these do nothing when they are clicked:\n{}", missed.join("\n"));
}

#[test]
fn every_job_has_its_switch() {
    let t = open(&Look { advanced: true, size: (1180, 3600), ..Default::default() });
    t.ctrl("2");
    let masters: BTreeSet<String> = app(&t).get_groups().iter().flat_map(|g| g.jobs.iter().collect::<Vec<_>>()).filter(|j| !j.master.is_empty()).map(|j| j.master.to_string()).collect();
    let used = sweep(&t, &[405.0], 3600);
    let missed: Vec<_> = masters.difference(&used).collect();
    assert!(masters.len() > 15 && missed.is_empty(), "{missed:?}");
    // a click on the line itself opens the job
    let mut opened = BTreeSet::new();
    for y in (110..3600).step_by(16) {
        t.click(150.0, y as f32);
        opened.insert(app(&t).get_job().to_string());
        t.key(slint::platform::Key::Escape);
    }
    let all: BTreeSet<String> = app(&t).get_groups().iter().flat_map(|g| g.jobs.iter().collect::<Vec<_>>()).map(|j| j.id.to_string()).collect();
    assert!(all.is_subset(&opened), "{:?}", all.difference(&opened).collect::<Vec<_>>());
}

#[test]
fn every_option_of_the_other_pages() {
    let height = 3000;
    let t = open(&Look { advanced: true, accounts: true, size: (1180, height), ..Default::default() });
    as_before(&t);
    t.ctrl("3");
    let shown = keys(app(&t).get_account_options().iter().chain(app(&t).get_farm().iter()));
    t.save("every-accounts");
    let used = sweep(&t, &[1085.0, 1125.0], height);
    assert!(shown.len() > 4 && shown.is_subset(&used), "accounts: {:?}", shown.difference(&used).collect::<Vec<_>>());
    t.ctrl("5");
    let a = app(&t);
    let shown = keys(a.get_emulator().iter().chain(a.get_looks().iter()).chain(a.get_phone().iter()).chain(a.get_about().iter()).chain(a.get_site_options().iter()));
    t.save("every-settings");
    let mut used = BTreeSet::new();
    for column in [520.0, 545.0, 1090.0, 1125.0] {
        used.extend(sweep(&t, &[column], height));
        app(&t).invoke_toggle("p:advanced".into(), true);
        t.settle();
        t.ctrl("5");
    }
    assert!(shown.len() > 15 && shown.is_subset(&used), "settings: {:?}", shown.difference(&used).collect::<Vec<_>>());
}

/// The wheel moves a page that is higher than the window.
#[test]
fn the_wheel_scrolls() {
    use slint::platform::{WindowAdapter, WindowEvent};
    let t = open(&Look { advanced: true, accounts: true, ..Default::default() });
    for (page, x) in [("2", 200.0), ("2", 800.0), ("3", 600.0), ("5", 600.0)] {
        t.ctrl(page);
        let before = t.picture();
        for _ in 0..5 {
            t.w.window().dispatch_event(WindowEvent::PointerScrolled { position: slint::LogicalPosition::new(x, 600.0), delta_x: 0.0, delta_y: -120.0 });
            t.wait(40);
        }
        assert_ne!(t.picture().d, before.d, "page {page} at {x}");
    }
}
