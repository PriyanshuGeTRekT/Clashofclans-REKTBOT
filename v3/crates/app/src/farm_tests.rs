//! The army window and the search in a made-up game.
use super::*;
use core3::testing::{bot, home, near, plain, put, tapped, Fake, Scene};
use core3::{Halt, Img};
use serde_json::json;

const ARMY_BUTTON: core3::Pt = (190, 850);
const LIST_ARROW: core3::Pt = (967, 91);

fn menu() -> Img {
    let mut s = plain([90, 90, 90]);
    put(&mut s, "army_button", ARMY_BUTTON);
    s
}

fn army(open_list: bool) -> Img {
    let mut s = plain([60, 90, 130]);
    put(&mut s, "army_dropdown", LIST_ARROW);
    for i in 0..if open_list { 4 } else { 0 } {
        put(&mut s, "army_bar", (900, 193 + 90 * i));
    }
    s
}

/// The window misses this many taps on its X. Returns the army that was chosen, and is the window closed.
fn choose(missed: usize) -> (Vec<i32>, bool) {
    let state = std::sync::Arc::new(std::sync::Mutex::new((0, missed, vec![])));
    let inner = state.clone();
    let fake = Fake::new(menu(), move |s: &mut Scene, what: &str| {
        let Some(t) = tapped(what) else { return };
        let mut g = inner.lock().unwrap();
        match g.0 {
            0 if near(t, ARMY_BUTTON, 40) => g.0 = 1,
            1 if near(t, LIST_ARROW, 40) => g.0 = 2,
            2 if t.1 > 150 => {
                g.2.push((t.1 - 193 + 45) / 90);
                g.0 = 1;
            }
            1 if near(t, p::HOME_ARMY_TAB_CLOSE, 40) && g.1 > 0 => g.1 -= 1,
            1 if near(t, p::HOME_ARMY_TAB_CLOSE, 40) => g.0 = 0,
            _ => {}
        }
        s.screen = [menu(), army(false), army(true)][g.0].clone();
    });
    let b = bot(fake, &[("LOOTMAX_ENABLED", json!(true)), ("LOOTMAX_ARMY_SLOT", json!(2)), ("SELECTED_ARMY_SLOT", json!(0))]);
    let mut table = Table::default();
    Farm::new(&b, &mut table).choose_army(Army::Farm).unwrap();
    let g = state.lock().unwrap();
    (g.2.clone(), g.0 == 0)
}

#[test]
fn the_army_window_is_closed_even_when_taps_are_missed() {
    assert_eq!(choose(0), (vec![2], true));
    assert_eq!(choose(3), (vec![2], true));
}

#[test]
fn with_loot_maxxing_the_trained_army_means_the_trained_army() {
    let fake = Fake::new(menu(), |_, _| {});
    let b = bot(fake.clone(), &[("LOOTMAX_ENABLED", json!(true)), ("LOOTMAX_ARMY_SLOT", json!(8)), ("SELECTED_ARMY_SLOT", json!(1))]);
    let mut table = Table::default();
    Farm::new(&b, &mut table).choose_army(Army::Farm).unwrap();
    assert!(fake.taps().is_empty(), "{:?}", fake.taps());
}

#[test]
fn a_search_that_never_left_the_village_starts_again_without_a_restart() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let mut table = Table::default();
    let mut farm = Farm::new(&b, &mut table);
    for _ in 0..3 {
        assert_eq!(farm.search(), Ok(None));
    }
    assert!(matches!(farm.search(), Err(Halt::Lost(_))), "but not for ever");
}

#[test]
fn a_slow_search_gets_more_time() {
    let b = bot(Fake::new(plain([200, 190, 180]), |_, _| {}), &[]);
    let mut table = Table::default();
    let start = b.now();
    assert!(matches!(Farm::new(&b, &mut table).search(), Err(Halt::Lost(_))));
    let waited = b.now() - start;
    assert!((40.0..70.0).contains(&waited), "{waited}");
}

#[test]
fn a_missed_tap_on_battle_is_repeated() {
    let mut missed = 1;
    let fake = Fake::new(home(), move |s: &mut Scene, what: &str| {
        if tapped(what).is_some_and(|t| near(t, p::HOME_ATTACK_BUTTON, 60)) {
            if missed == 0 {
                s.screen = menu();
            }
            missed = (missed - 1).max(0);
        }
    });
    let b = bot(fake.clone(), &[]);
    let mut table = Table::default();
    Farm::new(&b, &mut table).open_battle_menu().unwrap();
    assert_eq!(fake.taps().len(), 2, "and not again once it is open");
}
