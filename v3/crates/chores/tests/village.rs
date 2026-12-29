mod common;
use chores::{collect, helpers, intro, login, needs_zoom, obstacles, rewards, supertroops, treasury};
use common::*;
use core3::testing::*;
use core3::{Bot, Frame, Img};
use std::sync::Arc;

fn never(b: Bot, fake: Arc<Fake>) {
    for (name, due) in [("collect", collect::due as fn(&Bot) -> bool), ("treasury", treasury::due), ("rewards", rewards::due), ("obstacles", obstacles::due),
        ("helpers", helpers::due), ("supertroops", supertroops::due), ("trader", chores::trader::due), ("donate", chores::donate::due)] {
        assert!(!due(&b), "{name} is off by default");
    }
    assert!(!needs_zoom(&b) && fake.done().is_empty());
}

#[test]
fn everything_is_off_until_it_is_switched_on() {
    let fake = Fake::new(home(), |_, _| {});
    never(bot(fake.clone(), &[]), fake);
    let b = bot(Fake::new(home(), |_, _| {}), &[("REMOVE_OBSTACLES", true.into())]);
    assert!(needs_zoom(&b));
    b.later("obstacles", 100.0);
    assert!(!needs_zoom(&b));
    let b = bot(Fake::new(home(), |_, _| {}), &[("CLAIM_EVENT_REWARDS", true.into()), ("DONATE_ENABLED", true.into())]);
    assert!(rewards::due(&b) && chores::donate::due(&b) && !needs_zoom(&b));
}

// ---- collect ----

fn with_bubbles(gold: &[(i32, i32)], elixir: &[(i32, i32)]) -> Img {
    let mut s = home();
    gold.iter().for_each(|at| put_colour(&mut s, "collect", "collect_bubble_gold", *at));
    elixir.iter().for_each(|at| put_colour(&mut s, "collect", "collect_bubble_elixir", *at));
    s
}

#[test]
fn one_tap_per_kind_and_buttons_are_no_bubbles() {
    // the last gold bubble lies on the game's own buttons
    let s = with_bubbles(&[(600, 300), (700, 500), (1500, 200)], &[(800, 400)]);
    let fake = Fake::new(s, |s, what| if tapped(what).is_some_and(|t| near(t, (600, 300), 20) || near(t, (700, 500), 20)) { s.screen = with_bubbles(&[], &[(800, 400)]) });
    let b = bot(fake.clone(), &[("COLLECT_RESOURCES", true.into())]);
    assert!(collect::due(&b));
    collect::run(&b).unwrap();
    let taps = fake.taps();
    assert!(near(taps[0], (600, 300), 8) || near(taps[0], (700, 500), 8));
    assert!(near(taps[1], (1544, 578), 8), "let go of the building first: {taps:?}");
    assert!(near(taps[2], (800, 400), 8));
    assert_eq!(taps.len(), 4, "a full storage is not tapped again: {taps:?}");
    assert!(!collect::due(&b));
}

fn with_cart() -> Img {
    let mut s = home();
    put_colour(&mut s, "collect", "collect_label", (700, 400));
    s
}

#[test]
fn the_loot_cart_is_a_setting() {
    for on in [true, false] {
        let fake = Fake::new(with_cart(), |s, what| {
            let Some(t) = tapped(what) else { return };
            if near(t, (700, 440), 10) {
                put(&mut s.screen, "collect_cart_button", (800, 650));
            } else if near(t, (800, 650), 10) {
                s.screen = home();
            }
        });
        collect::run(&bot(fake.clone(), &[("COLLECT_LOOT_CART", on.into())])).unwrap();
        let taps = fake.taps();
        assert_eq!(taps.len(), if on { 3 } else { 0 }, "{taps:?}");
        assert!(!on || near(taps[1], (800, 650), 8));
    }
}

fn cart_window(full: bool) -> Img {
    let mut s = plain([90, 120, 150]);
    put(&mut s, "bb_cart_art", (440, 720));
    fill(&mut s, (1078, 722, 1276, 796), if full { [40, 200, 120] } else { [150; 3] });
    s
}

#[test]
fn a_full_elixir_cart_is_collected_before_its_window_is_closed() {
    let mut s = plain([60, 160, 110]);
    put_colour(&mut s, "collect", "collect_bubble_bb_elixir", (1000, 150));
    let fake = Fake::new(s, |s, what| {
        let Some(t) = tapped(what) else { return };
        s.screen = if near(t, (1000, 150), 10) { cart_window(true) } else if near(t, (1177, 759), 10) { cart_window(false) } else { plain([60, 160, 110]) };
    });
    let b = bot(fake.clone(), &[]);
    assert_eq!(collect::builder_base(&b).unwrap(), 1);
    let taps = fake.taps();
    assert!(near(taps[1], (1177, 759), 8) && near(taps[2], (1340, 88), 8), "{taps:?}");
    assert!(collect::elixir_cart(&b).unwrap(), "it was emptied a moment ago");
    assert_eq!(fake.taps().len(), 3);
}

#[test]
fn the_cart_is_also_tapped_during_an_attack_and_tried_twice() {
    let base = || {
        let mut s = plain([60, 160, 110]);
        put_colour(&mut s, "collect", "collect_bubble_bb_axes", (1050, 170));
        s
    };
    let fake = Fake::new(base(), move |s, what| {
        let Some(t) = tapped(what) else { return };
        if near(t, (1050, 170), 10) {
            s.step += 1; // the first tap only lets go of a collector
            s.screen = if s.step == 2 { cart_window(false) } else { base() };
        }
    });
    assert!(!collect::elixir_cart(&bot(fake.clone(), &[])).unwrap(), "it was empty");
    assert_eq!(fake.scene.lock().unwrap().step, 2);
    assert_eq!(tapped_in(&fake.taps(), (1078, 722, 1276, 796)), 0, "a grey Collect is not pressed");
}

// ---- treasury ----

fn storages(gold: f64) -> Img {
    let mut s = home();
    fill(&mut s, (1536 - (286.0 * gold) as i32, 26, 1536, 40), [40, 220, 240]);
    fill(&mut s, (1400, 88, 1536, 102), [220, 60, 220]); // elixir 48 %
    s
}

fn treasury_window(share: f64) -> Img {
    let mut s = plain([200, 210, 215]);
    put(&mut s, "castle_treasury_title", (820, 140));
    for (y1, y2) in [(226, 262), (300, 334), (380, 414)] {
        fill(&mut s, (790, y1, 790 + (467.0 * share) as i32, y2), [60, 200, 90]);
    }
    fill(&mut s, (690, 600, 940, 710), [60, 200, 90]);
    s
}

/// A village with a castle at (709, 347). Returns the taps.
fn visit_treasury(gold: f64, share: f64, okay: Option<bool>, label: bool) -> Vec<(i32, i32)> {
    let mut village = storages(gold);
    if label {
        put_colour(&mut village, "collect", "castle_request_label", (700, 300));
    }
    let start = village.clone();
    let fake = Fake::new(village.clone(), move |s, what| {
        let Some(t) = tapped(what) else { return };
        if near(t, (709, 347), 10) {
            put(&mut s.screen, "castle_treasury_button", (1000, 710));
        } else if near(t, (1000, 710), 10) && s.step == 0 {
            s.screen = treasury_window(share);
            s.step = 1;
        } else if near(t, (815, 655), 12) && s.step == 1 {
            s.step = 2;
            match okay {
                Some(ours) => {
                    if !ours {
                        s.screen = plain([90, 90, 90]);
                    }
                    put(&mut s.screen, "okay_button", (980, 520));
                }
                None => s.screen = treasury_window(0.0),
            }
        } else if near(t, (980, 520), 10) {
            s.screen = treasury_window(0.0);
        } else if near(t, (1250, 142), 10) {
            s.screen = start.clone();
        }
    });
    let b = bot(fake.clone(), &[("TREASURY_COLLECT", true.into())]);
    b.set_account_for_test();
    assert!(treasury::due(&b));
    treasury::run(&b).unwrap();
    assert!(!treasury::due(&b));
    fake.taps()
}

trait Account {
    fn set_account_for_test(&self);
}

impl Account for Bot {
    /// Settings stay as they are: only the default account is used, whose castle is forgotten first.
    fn set_account_for_test(&self) {
        let _ = std::fs::remove_file(core3::paths::data("logs/clan_castle.json"));
    }
}

#[test]
fn the_treasury() {
    let collect = (690, 600, 940, 710);
    // the castle's place is one file for all of these, so they run one after another
    let taps = visit_treasury(0.5, 0.95, None, true);
    assert_eq!(tapped_in(&taps, collect), 1, "{taps:?}");
    assert!(near(taps[taps.len() - 2], (1250, 142), 8), "the window is closed: {taps:?}");
    let saved = std::fs::read_to_string(core3::paths::data("logs/clan_castle.json")).unwrap();
    assert_eq!(saved.replace(' ', ""), r#"{"":[709,347]}"#);

    assert_eq!(tapped_in(&visit_treasury(0.5, 0.6, None, true), collect), 0, "not full enough");
    assert_eq!(tapped_in(&visit_treasury(0.9, 0.95, None, true), collect), 0, "no room for the gold");
    assert_eq!(tapped_in(&visit_treasury(0.5, 0.95, Some(true), true), (960, 500, 1000, 540)), 1, "its own question is answered");
    assert_eq!(tapped_in(&visit_treasury(0.5, 0.95, Some(false), true), (960, 500, 1000, 540)), 0, "an unknown Okay is not pressed");
    assert_eq!(visit_treasury(0.5, 0.95, None, false).len(), 0, "no label and no known place: nothing is tapped");
}

// ---- rewards ----

#[test]
fn every_event_is_claimed_once() {
    fn list() -> Img {
        let mut s = plain([80, 90, 100]);
        put(&mut s, "events_title", (800, 66));
        put(&mut s, "events_claim", (1100, 400)); // stays there although there is nothing more to give
        s
    }
    let fake = Fake::new(home(), |s, what| {
        let Some(t) = tapped(what) else { return };
        if near(t, (395, 838), 10) || near(t, (1380, 70), 10) {
            s.screen = list();
        } else if near(t, (1100, 400), 10) {
            s.screen = plain([30, 40, 50]);
            put(&mut s.screen, "upgrade_window_close", (1380, 70));
        } else if near(t, (1318, 66), 10) {
            s.screen = home();
        }
    });
    let b = bot(fake.clone(), &[("CLAIM_EVENT_REWARDS", true.into())]);
    rewards::run(&b).unwrap();
    assert_eq!(tapped_in(&fake.taps(), (1080, 380, 1120, 420)), 1);
    assert!(b.is_home().unwrap() && !rewards::due(&b));
}

// ---- obstacles ----

/// Paint an obstacle: only its opaque part.
fn grow(s: &mut Img, kind: &str, middle: (i32, i32)) {
    let raw = Img::decode_with_alpha(&std::fs::read(core3::paths::app(&format!("templates/obstacles/obstacle_{kind}.png"))).unwrap()).unwrap();
    for y in 0..raw.h {
        for x in 0..raw.w {
            let (p, at) = (raw.px(x, y), (middle.0 - raw.w as i32 / 2 + x as i32, middle.1 - raw.h as i32 / 2 + y as i32));
            if p[3] > 127 {
                fill(s, (at.0, at.1, at.0 + 1, at.1 + 1), [p[0], p[1], p[2]]);
            }
        }
    }
}

const TREES: [(&str, (i32, i32)); 4] = [("tree", (500, 300)), ("pine", (700, 500)), ("snow_stump", (900, 350)), ("trunk", (1000, 550))];

fn garden() -> Img {
    let mut s = home();
    TREES.iter().for_each(|(k, at)| grow(&mut s, k, *at));
    grow(&mut s, "tree", (1450, 200)); // behind the game's own buttons
    s
}

#[test]
fn finds_trees_on_any_ground() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let mut found = obstacles::find(&b, &Frame::new(garden()));
    found.sort_by_key(|f| f.1);
    assert_eq!(found, TREES.map(|(k, at)| (k.to_string(), at)));
    assert!(obstacles::find(&b, &Frame::new(home())).is_empty());
}

#[test]
fn only_what_has_a_remove_button_is_removed_and_scenery_comes_last() {
    let scenery = |t| near(t, (500, 300), 10);
    let fake = Fake::new(garden(), move |s, what| {
        let Some(t) = tapped(what) else { return };
        s.screen = garden();
        if TREES.iter().any(|(_, at)| near(t, *at, 10)) && !scenery(t) {
            put(&mut s.screen, "obstacle_remove_button", (800, 700));
            if near(t, (700, 500), 10) {
                put(&mut s.screen, "info_add_wall_text", (600, 700)); // walls: there "Remove Wall" is a button too
            }
        }
    });
    let b = bot(fake.clone(), &[("REMOVE_OBSTACLES", true.into())]);
    obstacles::run(&b).unwrap();
    assert_eq!(tapped_in(&fake.taps(), (780, 690, 820, 710)), 2, "{:?}", fake.taps());
    let before = fake.taps().len();
    obstacles::run(&b).unwrap();
    let taps = fake.taps()[before..].to_vec();
    let first = taps.iter().position(|t| scenery(*t)).unwrap();
    let last = taps.iter().rposition(|t| near(*t, (900, 350), 10) || near(*t, (1000, 550), 10)).unwrap();
    assert!(first > last, "{taps:?}");
}

#[test]
fn a_village_full_of_trees_takes_several_runs() {
    let forest = || {
        let mut s = home();
        (0..15).for_each(|i| grow(&mut s, "bush", (400 + 60 * (i % 8), 400 + 60 * (i / 8))));
        s
    };
    let fake = Fake::new(forest(), move |s, what| {
        if let Some(t) = tapped(what) {
            s.screen = forest();
            if t.1 < 480 {
                put(&mut s.screen, "obstacle_remove_button", (800, 700));
            }
        }
    });
    let b = bot(fake.clone(), &[]);
    obstacles::run(&b).unwrap();
    assert_eq!(tapped_in(&fake.taps(), (780, 690, 820, 710)), 10);
    assert!(b.next_time("obstacles") - b.now() <= 300.0, "the rest comes soon");
}

// ---- helpers ----

#[test]
fn a_helper_that_rests_is_left_alone_and_the_other_one_works() {
    fn hut() -> Img {
        let mut s = home();
        put(&mut s, "helperhut_title", (800, 600));
        put(&mut s, "helperhut_bar_builder", (700, 720));
        put(&mut s, "helperhut_available_in", (700, 660));
        put(&mut s, "helperhut_bar_lab", (900, 720));
        s
    }
    let fake = Fake::new(home(), |s, what| {
        let Some(t) = tapped(what) else { return };
        if near(t, (640, 420), 10) {
            s.screen = hut();
        } else if near(t, (900, 720), 10) {
            s.screen = plain([200; 3]);
            put(&mut s.screen, "upgrade_window_close", (1400, 70));
            fill(&mut s.screen, (1200, 300, 1400, 360), [60, 200, 90]);
            fill(&mut s.screen, (1200, 500, 1400, 560), [60, 200, 90]);
        } else if near(t, (1300, 330), 12) {
            fill(&mut s.screen, (700, 600, 900, 670), [60, 200, 90]);
        } else {
            s.screen = home();
        }
    });
    let b = bot(fake.clone(), &[("HELPER_HUT_ENABLED", true.into()), ("HELPER_HUT_POS", serde_json::json!([640, 420]))]);
    helpers::run(&b).unwrap();
    let taps = fake.taps();
    let wanted = [(640, 420), (900, 720), (1300, 330), (800, 635)];
    assert!(taps.len() >= 4 && wanted.iter().zip(&taps).all(|(w, t)| near(*w, *t, 12)), "{taps:?}");
    let hours = (b.next_time("helpers") - b.now()) / 3600.0;
    assert!((1.9..=4.0).contains(&hours));
}

// ---- super troops ----

fn barrel_window(page: usize) -> Img {
    let mut s = plain([120, 90, 60]);
    put(&mut s, "supertroop_window_badge", (800, 110));
    put(&mut s, if page == 0 { "card_super_archer" } else { "card_sneaky_goblin" }, (700, 370));
    s
}

fn barrel(potion: bool, affordable: bool) -> Arc<Fake> {
    Fake::new(home(), move |s, what| {
        if what.starts_with("swipe 800") {
            s.screen = barrel_window(1);
        }
        let Some(t) = tapped(what) else { return };
        if near(t, (225, 215), 10) {
            s.screen = barrel_window(0);
        } else if near(t, (700, 530), 10) {
            put(&mut s.screen, "supertroop_dialog_close", (1413, 68));
            if affordable {
                put(&mut s.screen, "supertroop_activate", (1120, 785));
            }
            if potion {
                put(&mut s.screen, "supertroop_potion", (865, 785));
            }
        } else if near(t, (1120, 785), 10) || near(t, (865, 785), 10) {
            put(&mut s.screen, "supertroop_confirm_title", (800, 160));
            put(&mut s.screen, "supertroop_confirm_button", (790, 665));
        } else if near(t, (1370, 85), 10) {
            s.screen = home();
        } else {
            s.screen = barrel_window(0);
        }
    })
}

#[test]
fn boosts_both_troops_wherever_they_are_in_the_list() {
    let fake = barrel(false, true);
    let b = bot(fake.clone(), &[("SUPER_TROOP_ENABLED", true.into()), ("SUPER_TROOPS", "sneaky goblin, Super Archer, super_giant".into()), ("SUPER_TROOP_USE_POTION", true.into())]);
    assert!(supertroops::due(&b));
    supertroops::run(&b).unwrap();
    assert_eq!(tapped_in(&fake.taps(), (1100, 770, 1140, 800)), 2, "no potion there: dark elixir. {:?}", fake.taps());
    assert_eq!(tapped_in(&fake.taps(), (770, 650, 810, 680)), 2);
    assert!(b.is_home().unwrap());
}

#[test]
fn a_potion_is_used_only_when_that_is_set_and_nothing_when_it_can_not_be_paid() {
    for (set, potion, affordable, dark, by_potion) in [(true, true, true, 0, 1), (false, true, true, 1, 0), (false, true, false, 0, 0)] {
        let fake = barrel(potion, affordable);
        let b = bot(fake.clone(), &[("SUPER_TROOPS", "super_archer".into()), ("SUPER_TROOP_USE_POTION", set.into())]);
        supertroops::run(&b).unwrap();
        let taps = fake.taps();
        assert_eq!((tapped_in(&taps, (1100, 770, 1140, 800)), tapped_in(&taps, (845, 770, 885, 800))), (dark, by_potion));
    }
}

// ---- what comes before the village ----

#[test]
fn windows_before_the_village() {
    for (key, at, name) in [("maintenance_break", (800, 450), "maintenance_break"), ("piggy_bank", (800, 300), "piggy_bank"), ("card_screen", (800, 300), "card_open"),
        ("claim_daily", (1304, 701), "return_bonus"), ("welcome_back", (800, 115), "welcome_back"), ("event_dialog", (800, 300), "event_dialog")] {
        let mut s = plain([70, 60, 50]);
        put(&mut s, key, at);
        let fake = Fake::new(s, |_, _| {});
        let b = bot(fake.clone(), &[]);
        let f = b.grab().unwrap();
        assert_eq!(login::check(&b, &f).unwrap(), Some(name));
        assert_eq!(fake.taps().is_empty(), key == "maintenance_break");
    }
    let fake = Fake::new(home(), |_, _| {});
    let b = bot(fake.clone(), &[]);
    assert_eq!(login::check(&b, &b.grab().unwrap()).unwrap(), None);
    assert!(!intro::run(&b).unwrap() && fake.done().is_empty());
}

#[test]
fn the_tour_is_worked_through() {
    let mut s = plain([70, 60, 50]);
    put(&mut s, "event_dialog", (500, 300));
    put(&mut s, "new_ui", (1100, 600));
    let fake = Fake::new(s, |_, _| {});
    let b = bot(fake.clone(), &[]);
    assert_eq!(login::check(&b, &b.grab().unwrap()).unwrap(), Some("new_ui"));
    assert_eq!(fake.done().len(), 31);
    assert_eq!(fake.done()[25], "swipe 1251 737 781 1 1580");
}

#[test]
fn waits_while_the_village_is_attacked_but_not_for_ever() {
    let mut s = plain([70, 60, 50]);
    put(&mut s, "village_under_attack", (800, 450));
    let b = bot(Fake::new(s, |_, _| {}), &[]);
    let start = b.now();
    login::wait_for_attack_to_end(&b).unwrap();
    assert!((180.0..200.0).contains(&(b.now() - start)));
}
