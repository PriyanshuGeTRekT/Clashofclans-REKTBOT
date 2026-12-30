//! Walls: paid with the right loot, never with rings, and found again when something went wrong.
mod common;
use common::*;
use serde_json::json;
use std::sync::Arc;
use village::{reading::Loot, walls};

fn start(v: &Arc<Village>, more: &[(&str, serde_json::Value)]) -> core3::Bot {
    let mut s = vec![("UPGRADE_WALLS", json!(true))];
    s.extend_from_slice(more);
    bot_on(v.clone(), &s)
}

#[test]
fn both_resources_in_one_visit() {
    let v = Village::new(vec![walls(12, 4_000_000, 3, &[GOLD, ELIXIR]), walls(11, 2_000_000, 30, &[GOLD, ELIXIR])]);
    let b = start(&v, &[]);
    assert!(walls::due(&b));
    let t = b.now();
    walls::run(&b).ok().unwrap();
    v.with(|s| {
        assert_eq!(s.paid, [(11, 4, GOLD), (11, 4, ELIXIR)]);
        assert_eq!((s.gold, s.elixir), (1_000_000, 1_000_000));
        assert_eq!((s.menus, s.bag_opened), (1, 0), "the menu stays open for all of it");
    });
    assert_eq!(b.stat(|s| s.walls), 8);
    assert!(b.now() - t < 60.0, "took {} s", b.now() - t);
}

#[test]
fn many_walls_in_tens() {
    let v = Village::new(vec![walls(5, 200_000, 60, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| s.elixir = 0);
    walls::run(&b).ok().unwrap();
    v.with(|s| {
        assert_eq!(s.paid, [(5, 45, GOLD)]);
        assert!(s.done.len() < 40, "{:?}", s.done);
    });
}

#[test]
fn off_means_off() {
    let v = Village::new(vec![walls(5, 200_000, 60, &[GOLD])]);
    let b = bot_on(v.clone(), &[]);
    assert!(!walls::due(&b));
    walls::run(&b).ok().unwrap();
    v.with(|s| assert!(s.done.is_empty()));
}

#[test]
fn storages_or_builders_not_ready() {
    let v = Village::new(vec![walls(5, 200_000, 60, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| s.builders = '0');
    walls::run(&b).ok().unwrap();
    v.with(|s| assert!(s.done.is_empty()));
    assert!(walls::due(&b), "looks again as soon as a builder is free");
}

/// The bag with the magic items lies where the tabs of the menu are.
#[test]
fn a_slow_menu_does_not_open_the_bag() {
    let v = Village::new(vec![walls(11, 2_000_000, 3, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| s.opens_in = Some(3.2));
    walls::run(&b).ok().unwrap();
    v.with(|s| assert_eq!((s.bag_opened, s.paid.len()), (0, 1)));
}

#[test]
fn a_menu_that_stays_shut_is_no_proof_that_there_are_no_walls() {
    let v = Village::new(vec![walls(11, 2_000_000, 3, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| s.opens_in = None);
    walls::run(&b).ok().unwrap();
    v.with(|s| {
        assert_eq!((s.bag_opened, s.paid.len()), (0, 0));
        s.opens_in = Some(0.4);
        s.now += 200.0;
    });
    assert!(walls::due(&b));
    walls::run(&b).ok().unwrap();
    v.with(|s| assert_eq!(s.paid.len(), 1));
}

#[test]
fn an_open_bag_is_closed_first() {
    let v = Village::new(vec![walls(11, 2_000_000, 3, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| s.lose = 1); // and the first tap on the row gets lost
    walls::run(&b).ok().unwrap();
    v.with(|s| {
        assert_eq!(s.paid.len(), 1);
        s.gold = 9_000_000;
        s.bag = true;
    });
    b.wait(1.0).ok().unwrap();
    // the storages behind the window are dark, so nothing starts
    walls::run(&b).ok().unwrap();
    v.with(|s| assert_eq!(s.paid.len(), 1));
}

#[test]
fn rings_are_never_spent() {
    // the ring's button first, once with an icon that looks like gold
    for icon in [PURPLE_RING, GOLD] {
        let mut row = walls(16, 3_000_000, 5, &[GOLD]);
        row.pay.insert(0, (icon, 12));
        let v = Village::new(vec![row]);
        let b = start(&v, &[]);
        v.with(|s| s.elixir = 0);
        walls::run(&b).ok().unwrap();
        v.with(|s| {
            assert_eq!(s.rings_spent, 0);
            assert_eq!(s.paid, [(16, 3, GOLD)]);
            assert_eq!(s.gold, 0);
        });
    }
    let v = Village::new(vec![Walls { level: 17, price: 5_000_000, count: 5, pay: vec![(PURPLE_RING, 8)] }]);
    let b = start(&v, &[]);
    walls::run(&b).ok().unwrap();
    v.with(|s| assert!(s.paid.is_empty() && s.rings_spent == 0));
}

#[test]
fn only_the_chosen_levels() {
    let rows = vec![walls(14, 3_000_000, 5, &[GOLD]), walls(13, 2_000_000, 5, &[GOLD]), walls(12, 1_000_000, 5, &[GOLD])];
    let v = Village::new(rows.clone());
    let b = start(&v, &[("WALL_LEVELS", json!("13"))]);
    walls::run(&b).ok().unwrap();
    v.with(|s| assert_eq!(s.paid, [(13, 4, GOLD)]));
    // text without any level: nothing instead of everything
    let v = Village::new(rows);
    let b = start(&v, &[("WALL_LEVELS", json!("abc"))]);
    walls::run(&b).ok().unwrap();
    v.with(|s| assert!(s.done.is_empty()));
}

#[test]
fn no_walls_left_waits_an_hour() {
    let v = Village::new(vec![]);
    let b = start(&v, &[]);
    walls::run(&b).ok().unwrap();
    assert!(!walls::due(&b));
    v.with(|s| s.now += 3000.0);
    assert!(!walls::due(&b));
    v.with(|s| s.now += 700.0);
    assert!(walls::due(&b));
}

#[test]
fn too_dear_walls_are_not_even_selected() {
    let v = Village::new(vec![walls(18, 20_000_000, 9, &[GOLD, ELIXIR])]);
    let b = start(&v, &[]);
    walls::run(&b).ok().unwrap();
    v.with(|s| {
        assert!(s.paid.is_empty());
        s.now += 700.0; // the storages fill up: no need to wait an hour
    });
    assert!(walls::due(&b));
}

#[test]
fn a_payment_that_does_not_happen_is_not_counted() {
    let v = Village::new(vec![walls(11, 2_000_000, 3, &[GOLD])]);
    let b = start(&v, &[]);
    v.with(|s| (s.broken, s.elixir) = (true, 0));
    walls::run(&b).ok().unwrap();
    assert_eq!(b.stat(|s| s.walls), 0);
    v.with(|s| assert!(s.done.iter().filter(|d| d.starts_with("tap")).count() < 15, "does not try over and over"));
}

/// In some villages the list has the dear walls at the bottom. The cheap ones come first there too.
#[test]
fn a_list_that_rises_is_read_from_the_top() {
    let list = |levels: &[u32]| levels.iter().map(|l| walls(*l, (*l as i64 - 9) * 1_000_000, 1, &[GOLD])).collect::<Vec<_>>();
    let up = Village::new(list(&[11, 12, 13, 14, 15]));
    let down = Village::new(list(&[15, 14, 13, 12, 11]));
    for v in [up, down] {
        let b = start(&v, &[]);
        v.with(|s| s.elixir = 0);
        walls::run(&b).ok().unwrap();
        v.with(|s| assert_eq!(s.paid, [(11, 1, GOLD), (12, 1, GOLD), (13, 1, GOLD)]));
    }
}

/// "Upgrade Wall to Level 20?" with Confirm comes for a single wall, not the question with Okay.
#[test]
fn a_single_wall_is_confirmed_in_the_big_window() {
    for menu_closes in [false, true] {
        let v = Village::new(vec![walls(12, 5_000_000, 9, &[GOLD])]);
        let b = start(&v, &[]);
        v.with(|s| (s.wall_window, s.menu_closes) = (Some(GOLD), menu_closes));
        walls::run(&b).ok().unwrap();
        v.with(|s| assert_eq!((s.paid.clone(), s.gold), (vec![(12, 1, GOLD)], 4_000_000), "menu closes: {menu_closes}"));
        assert_eq!(b.stat(|s| s.walls), 1);
    }
}

#[test]
fn the_big_window_must_take_what_was_chosen() {
    for (icon, broken) in [(ELIXIR, false), (PURPLE_RING, false), (GOLD, true)] {
        let v = Village::new(vec![walls(12, 5_000_000, 9, &[GOLD])]);
        let b = start(&v, &[]);
        v.with(|s| (s.wall_window, s.broken) = (Some(icon), broken));
        walls::run(&b).ok().unwrap();
        v.with(|s| assert!(s.paid.is_empty() && s.rings_spent == 0 && s.gold == 9_000_000));
        assert_eq!(b.stat(|s| s.walls), 0);
        assert!(!walls::due(&b), "left alone for a while");
    }
    assert!(walls::window_is_for_walls("UpgRade Wall to Level 20?") && walls::window_is_for_walls(""));
    assert!(!walls::window_is_for_walls("Upgrade Cannon to Level 20?") && !walls::window_is_for_walls("Use a Wall Ring to upgrade?"));
}

#[test]
fn the_question_is_read() {
    use walls::Question::*;
    let q = |t: &str| walls::question(t, Loot::Gold, Some(192_000));
    assert_eq!(q("Upgrade Walls\nDo you really want to upgrade the selected Walls for 192000 Builder Gold?"), Fine);
    assert_eq!(q("do you want to upgrade the walls for 192 000?"), Fine);
    assert_eq!(q(""), Fine);
    assert_eq!(q("ia\n"), Fine);
    assert_eq!(q("ia 250 ~"), Wrong);
    assert_eq!(q("Use 3 Wall Rings to upgrade the selected Walls?"), Wrong);
    assert_eq!(q("Buy the missing gold for 120 gems?"), Wrong);
    assert_eq!(q("Remove this obstacle?"), Wrong);
}


#[test]
fn walls_of_the_builder_base() {
    let row = || vec![walls(5, 200_000, 60, &[GOLD])];
    let v = Village::new(row());
    v.with(|s| (s.gold, s.elixir) = (1_100_000, 0));
    walls::run_builder_base(&bot_on(v.clone(), &[])).ok().unwrap();
    v.with(|s| assert!(s.done.is_empty(), "switched off"));
    let on = [("BB_UPGRADE_WALLS", json!(true)), ("BB_WALL_MIN_LOOT", json!(1_000_000))];
    walls::run_builder_base(&bot_on(v.clone(), &on)).ok().unwrap();
    v.with(|s| assert_eq!((s.paid.clone(), s.gold), (vec![(5, 5, GOLD)], 100_000)));
    let v = Village::new(row());
    v.with(|s| (s.gold, s.elixir) = (900_000, 0));
    walls::run_builder_base(&bot_on(v.clone(), &on)).ok().unwrap();
    v.with(|s| assert!(s.done.is_empty(), "below the amount that was set"));
}
