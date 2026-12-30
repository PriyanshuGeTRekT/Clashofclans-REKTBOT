//! Upgrades from the Build menu: only what is switched on, chosen and affordable, and only with builders to spare.
mod common;
use common::*;
use serde_json::json;
use std::sync::Arc;
use village::menu::{Choice, Said, Tab};
use village::window::{parse_status, State};
use village::{find_pair, menu, upgrades};

fn start(v: &Arc<Village>, more: &[(&str, serde_json::Value)]) -> core3::Bot {
    let mut s = vec![("AUTO_UPGRADE_BUILDINGS", json!(true)), ("AUTO_UPGRADE_KEEP_BUILDERS", json!(0)), ("SMART_UPGRADE_ORDER", json!("list"))];
    s.extend_from_slice(more);
    bot_on(v.clone(), &s)
}

#[test]
fn off_means_off() {
    let v = Village::new(vec![]);
    let b = bot_on(v.clone(), &[]);
    assert!(!upgrades::due(&b));
    assert_eq!(upgrades::run(&b).ok(), Some(0));
    v.with(|s| assert!(s.done.is_empty()));
}

#[test]
fn as_many_as_there_are_builders() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    assert_eq!(upgrades::run(&b).ok(), Some(2));
    v.with(|s| assert_eq!((s.upgraded.len(), s.builders, s.bag_opened), (2, '0', 0)));
    assert!(!upgrades::due(&b), "the next look is later");
}

#[test]
fn builders_are_kept_free() {
    let v = Village::new(vec![]);
    let b = start(&v, &[("AUTO_UPGRADE_KEEP_BUILDERS", json!(1))]);
    assert_eq!(upgrades::run(&b).ok(), Some(1));
    v.with(|s| assert_eq!(s.builders, '1'));
    let b = start(&v, &[("AUTO_UPGRADE_KEEP_BUILDERS", json!(1))]);
    assert_eq!(upgrades::run(&b).ok(), Some(0));
    v.with(|s| assert_eq!(s.upgraded.len(), 1));
}

#[test]
fn cheapest_first_and_never_a_red_price() {
    let v = Village::new(vec![]);
    let b = start(&v, &[("SMART_UPGRADE_ORDER", json!("cheapest"))]);
    v.with(|s| (s.others, s.dear, s.builders) = (6, vec![0], '1'));
    assert_eq!(upgrades::run(&b).ok(), Some(1));
    let least = (1..6).map(price).min().unwrap();
    v.with(|s| assert_eq!(s.upgraded, [least]));
}

#[test]
fn the_least_price_counts() {
    let v = Village::new(vec![]);
    let b = start(&v, &[("AUTO_UPGRADE_MIN_COST", json!(60_000))]);
    v.with(|s| s.others = 6);
    upgrades::run(&b).ok().unwrap();
    v.with(|s| assert!(!s.upgraded.is_empty() && s.upgraded.iter().all(|p| *p >= 60_000), "{:?}", s.upgraded));
}

#[test]
fn a_magic_item_button_is_not_tapped() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    v.with(|s| (s.others, s.grey) = (4, true));
    assert_eq!(upgrades::run(&b).ok(), Some(0));
    let seen = v.with(|s| s.windows);
    assert_eq!(seen, 4);
    // those rows are remembered
    v.with(|s| s.now += 4000.0);
    upgrades::run(&b).ok().unwrap();
    v.with(|s| assert_eq!(s.windows, seen));
}

#[test]
fn a_question_for_gems_is_closed() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    v.with(|s| (s.others, s.gems) = (2, true));
    assert_eq!(upgrades::run(&b).ok(), Some(0));
    v.with(|s| assert!(s.upgraded.is_empty()));
}

#[test]
fn a_slow_menu_does_not_open_the_bag() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    v.with(|s| (s.opens_in, s.builders) = (Some(3.0), '1'));
    assert_eq!(upgrades::run(&b).ok(), Some(1));
    v.with(|s| assert_eq!(s.bag_opened, 0));
}

#[test]
fn a_laboratory_window_that_cannot_be_read_is_left_alone() {
    let v = Village::new(vec![]);
    let b = bot_on(v.clone(), &[("AUTO_UPGRADE_LAB", json!(true))]);
    assert_eq!(upgrades::run(&b).ok(), Some(0));
    // with a text reader the word on its button is enough for one tap, and without proof afterwards that is the last
    let most = core3::ocr::program().is_some() as usize;
    v.with(|s| assert!(s.upgraded.len() <= most && s.windows <= 1));
}

#[test]
fn the_window_decides_what_is_upgraded() {
    let v = Village::new(vec![]);
    let b = start(&v, &[("UPGRADE_PICK_BUILDINGS", json!(["Archer Tower", "Mega Thing"]))]);
    let c = Choice::new(&b.cfg(), Tab::Builders);
    assert_eq!(c.said("ARCHeR TOWeR x 3"), Said::Chosen);
    assert_eq!(c.said("Cannon x 3"), Said::Other("Cannon".into()));
    assert_eq!(c.said("Mega Thing"), Said::Chosen);
    assert_eq!(c.fits_window("Upgrade Archer Tower to Level 9?", "Archer Tower"), Some(true));
    assert_eq!(c.fits_window("Upgrade Cannon to Level 9?", "Archer Tower"), Some(false));
    assert_eq!(c.fits_window("~~", "Archer Tower"), None);
    assert_eq!(c.first(village::names::HEROES), Vec::<String>::new(), "no hero was chosen");
    assert_eq!(Choice::default().fits_window("anything", ""), Some(true));
}

#[test]
fn words_of_a_window() {
    let s = |t: &str| parse_status(t).state;
    assert_eq!(s("Rage Spell upgraded to level 6!"), State::Done);
    assert_eq!(s("Upgrading Dragon\nFinish Now"), State::Running);
    assert_eq!(s("Dragon Level 9\nLaboratory level 12 required"), State::Blocked);
    assert_eq!(s("Dragon Level 9\nConfirm"), State::Available);
    assert_eq!(s("???"), State::Unknown);
    let (before, after) = (parse_status("Dragon Level 9\nUpgrade"), parse_status("Dragon Level 10\nUpgrade"));
    assert!(after.shows_start_after(&before) && !before.shows_start_after(&before));
}

#[test]
fn tick_and_cross_of_a_new_building() {
    let button = |s: &mut core3::Img, at: (i32, i32), colour: [u8; 3]| {
        block(s, (at.0 - 35, at.1 - 35, at.0 + 35, at.1 + 35), colour);
        block(s, (at.0 - 15, at.1 - 6, at.0 + 15, at.1 + 6), [255; 3]);
    };
    let mut s = core3::testing::plain([60, 130, 90]);
    button(&mut s, (700, 400), [40, 40, 220]);
    assert_eq!(find_pair(&core3::Frame::new(s.clone())), None, "a red X alone is any window");
    let mut free = s.clone();
    button(&mut free, (850, 400), [40, 220, 100]);
    let p = find_pair(&core3::Frame::new(free)).unwrap();
    assert!(p.tick.is_some_and(|t| core3::testing::near(t, (850, 400), 3)) && core3::testing::near(p.cross, (700, 400), 3));
    button(&mut s, (850, 400), [130, 130, 130]);
    assert_eq!(find_pair(&core3::Frame::new(s)).unwrap().tick, None, "grey: the spot is taken");
}

#[test]
fn the_shown_tab_is_the_bright_one() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    for tab in [Tab::Pets, Tab::Lab, Tab::Builders] {
        let f = menu::open(&b, tab).ok().unwrap().unwrap();
        assert!(tab.is_shown(&f));
    }
    v.with(|s| assert_eq!((s.menus, s.bag_opened), (1, 0)));
}

#[test]
fn upgrades_of_the_builder_base() {
    let v = Village::new(vec![]);
    let b = bot_on(v.clone(), &[]);
    assert_eq!(upgrades::run_builder_base(&b).ok(), Some(0));
    v.with(|s| assert!(s.windows == 0 && s.menus == 0));
    let b = bot_on(v.clone(), &[("BB_AUTO_UPGRADE", json!(true)), ("BB_KEEP_BUILDERS", json!(1))]);
    assert_eq!(upgrades::run_builder_base(&b).ok(), Some(1));
    v.with(|s| assert_eq!((s.upgraded.len(), s.builders), (1, '1')));
}
