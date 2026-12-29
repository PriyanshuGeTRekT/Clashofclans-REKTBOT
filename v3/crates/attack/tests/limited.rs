//! War and ranked: nothing happens without the setting, and never more than allowed.
mod common;
use attack::{ranked, war};
use common::*;
use core3::testing::{put, plain};
use core3::Img;
use serde_json::json;

fn screen(parts: &[(&str, (i32, i32))]) -> Img {
    let mut s = plain([70, 70, 70]);
    for (k, p) in parts {
        put(&mut s, k, *p);
    }
    s
}

fn army() -> Vec<Card> {
    vec![card("troop_dragon", 10), card("hero_king", 0)]
}

fn war_game() -> std::sync::Arc<Game> {
    Game::new(army()).with(|w| {
        w.place = Place::Menu;
        w.stage.screen = Some({
            let mut s = core3::testing::home();
            put(&mut s, "war_icon_home", (100, 580));
            s
        });
        w.other = Box::new(|s, p| {
            s.step += 1;
            match s.step {
                1 => s.screen = Some(screen(&[("war_battle_day", (800, 150)), ("war_attacks_remaining", (800, 230)), ("war_recommended_target", (700, 500)), ("war_return_home", (104, 822))])),
                2 => {
                    assert!((p.0 - 700).abs() < 8 && (p.1 - 408).abs() < 8, "the base above the words, not {p:?}");
                    s.screen = Some(screen(&[("war_attack_button", (1015, 680))]));
                }
                _ => s.start_battle = true,
            }
        });
    })
}

#[test]
fn no_war_without_the_setting() {
    let g = war_game();
    let b = g.bot(&[]);
    assert!(!war::due(&b));
    assert!(!war::run(&b).unwrap());
    assert_eq!(g.see(|w| (w.done.len(), w.shots)), (0, 0));
}

#[test]
fn a_war_attack_is_counted_and_limited() {
    let g = war_game();
    let b = g.bot(&[("WAR_ATTACKS_ENABLED", json!(true)), ("WAR_MAX_ATTACKS", json!(1)), ("WAR_ATTACK_STRATEGY", json!("dragon"))]);
    assert!(war::due(&b));
    assert!(war::run(&b).unwrap());
    assert_eq!(g.dropped("troop_dragon").len(), 10);
    assert!(!war::due(&b), "the only attack is used");
    // a new start of the bot knows it too, until the next battle day
    let g = war_game().with(|w| w.now += 3600.0);
    let b = g.bot(&[("WAR_ATTACKS_ENABLED", json!(true)), ("WAR_MAX_ATTACKS", json!(1))]);
    assert!(!war::due(&b));
    g.0.lock().unwrap().now += 24.0 * 3600.0;
    assert!(war::due(&b));
}

#[test]
fn no_war_means_a_later_look() {
    let g = Game::new(army()).with(|w| w.place = Place::Village);
    let b = g.bot(&[("WAR_ATTACKS_ENABLED", json!(true)), ("WAR_MAX_ATTACKS", json!(2))]);
    assert!(!war::run(&b).unwrap());
    assert!(!war::due(&b));
    g.0.lock().unwrap().now += 1801.0;
    assert!(war::due(&b));
}

fn menu(parts: &'static [(&'static str, (i32, i32))]) -> std::sync::Arc<Game> {
    Game::new(army()).with(|w| {
        w.place = Place::Menu;
        w.stage.screen = Some(screen(parts));
        w.other = Box::new(|s, _| {
            s.step += 1;
            s.screen = Some(screen(&[("ranked_signup_dialog_title", (800, 135)), ("ranked_signup_confirm", (1090, 710))]));
        });
    })
}

#[test]
fn signs_up_only_when_that_is_wanted() {
    let g = menu(&[("ranked_signup", (710, 700))]);
    assert_eq!(ranked::battle_menu(&g.bot(&[])).unwrap(), None);
    assert_eq!(ranked::battle_menu(&g.bot(&[("RANKED_ATTACKS_ENABLED", json!(true))])).unwrap(), None);
    assert_eq!(g.see(|w| w.done.len()), 0);
    let b = g.bot(&[("RANKED_AUTO_SIGNUP", json!(true))]);
    assert_eq!(ranked::battle_menu(&b).unwrap(), Some(ranked::Action::SignedUp));
    assert_eq!(g.see(|w| w.done.len()), 2);
}

#[test]
fn no_ranked_attack_without_the_setting_or_a_counter() {
    let g = menu(&[("ranked_find_match_btn", (710, 700))]);
    assert_eq!(ranked::battle_menu(&g.bot(&[("RANKED_AUTO_SIGNUP", json!(true))])).unwrap(), None);
    // no number of attacks on the card: better none than one too many
    assert_eq!(ranked::battle_menu(&g.bot(&[("RANKED_ATTACKS_ENABLED", json!(true))])).unwrap(), None);
    assert!(!ranked::run_match(&g.bot(&[])).unwrap());
    assert_eq!(g.see(|w| w.done.len()), 0);
}

fn ranked_game(counter: &'static str) -> std::sync::Arc<Game> {
    Game::new(army()).with(|w| {
        w.place = Place::Menu;
        let mut s = screen(&[("ranked_find_match_btn", (710, 740))]);
        number(&mut s, counter, 680, 684, 18);
        w.stage.screen = Some(s);
        w.other = Box::new(|s, _| {
            s.step += 1;
            match s.step {
                1 => s.screen = Some(screen(&[("ranked_army_title", (160, 168)), ("ranked_army_attack", (1415, 800))])),
                2 => s.screen = Some(screen(&[("ranked_confirm_title", (800, 232)), ("ranked_confirm_attack", (955, 595))])),
                _ => s.start_battle = true,
            }
        });
    })
}

#[test]
fn a_ranked_attack_from_the_menu_to_the_village() {
    let g = ranked_game("3/14");
    let b = g.bot(&[("RANKED_ATTACKS_ENABLED", json!(true)), ("RANKED_MAX_PER_DAY", json!(1))]);
    let f = b.grab().unwrap();
    assert_eq!(ranked::counter(&b.vision, &f), Some((3, 14)));
    assert_eq!(ranked::battle_menu(&b).unwrap(), Some(ranked::Action::Match));
    assert!(ranked::run_match(&b).unwrap());
    assert_eq!(g.dropped("troop_dragon").len(), 10);
    // one a day is allowed here
    let menu = ranked_game("4/14").with(|_| {});
    let mut w = g.0.lock().unwrap();
    w.place = Place::Menu;
    w.stage.screen = menu.0.lock().unwrap().stage.screen.take();
    w.stage.step = 0;
    drop(w);
    assert_eq!(ranked::battle_menu(&b).unwrap(), None);
}

#[test]
fn no_ranked_attack_when_all_are_used() {
    assert_eq!(ranked::battle_menu(&ranked_game("14/14").bot(&[("RANKED_ATTACKS_ENABLED", json!(true))])).unwrap(), None);
}

#[test]
fn the_ranked_army() {
    let g = Game::new(vec![]);
    assert_eq!(ranked::army_slot(&g.bot(&[])), None);
    assert_eq!(ranked::army_slot(&g.bot(&[("RANKED_ARMY_SLOT", json!("3"))])), Some(3));
    assert_eq!(ranked::army_slot(&g.bot(&[("RANKED_ARMY_SLOT", json!("3")), ("SELECTED_ARMY_SLOT", json!(8))])), None);
}

#[test]
fn after_a_ranked_window_that_did_not_open_farming_goes_on() {
    let b = ranked_game("3/14").bot(&[("RANKED_ATTACKS_ENABLED", json!(true))]);
    assert_eq!(ranked::battle_menu(&b).unwrap(), Some(ranked::Action::Match));
    ranked::not_now(&b);
    assert_eq!(ranked::battle_menu(&b).unwrap(), None);
}
