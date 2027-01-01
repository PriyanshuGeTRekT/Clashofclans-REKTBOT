//! Whole battles in the made-up game, every strategy.
mod common;
use attack::{battle, STRATEGIES};
use common::*;
use core3::Halt;
use serde_json::json;

fn dragons() -> Vec<Card> {
    vec![card("troop_dragon", 10), card("troop_balloon", 4), card("siege_wrecker", 0), card("hero_king", 0), card("hero_queen", 0), card("spell_rage", 3), card("spell_freeze", 2)]
}

fn edragons() -> Vec<Card> {
    let mut c = dragons();
    c[0] = card("troop_edragon", 8);
    c
}

#[test]
fn dragons_go_in_together_and_everything_is_used() {
    let g = Game::new(dragons());
    let b = g.bot(&[]);
    let r = battle(&b, "farm", "dragon", [1, 2, 3]).unwrap().expect("a result");
    assert_eq!((r.kind.as_str(), r.strategy.as_str(), r.stars, r.offered), ("farm", "dragon", 2, [1, 2, 3]));
    assert_eq!(g.left(), Vec::<String>::new());
    let d = g.dropped("troop_dragon");
    assert_eq!(d.len(), 10);
    assert!(d[9].0 - d[0].0 < 1.0, "one line, no screenshots in between");
    assert_eq!(g.see(|w| w.place), Place::Village);
    // the spells follow the troops
    assert!(g.dropped("spell_rage").iter().all(|s| s.0 > d[9].0));
    assert_eq!(b.stat(|s| s.attacks), 1);
}

#[test]
fn a_battle_that_gives_cards_ends_in_the_village() {
    for gifts in [1, 2] {
        let g = Game::new(dragons()).with(|w| w.gifts = gifts);
        let b = g.bot(&[]);
        let start = b.now();
        assert!(battle(&b, "farm", "dragon", [1, 2, 3]).unwrap().is_some());
        g.see(|w| {
            assert_eq!((w.place, w.gifts), (Place::Village, 0));
            assert!(!w.done.iter().any(|d| d.starts_with("tap on the village")), "{:?}", w.done.iter().rev().take(5).collect::<Vec<_>>());
            assert!(w.now - start < 150.0, "no waiting at the end: {}", w.now - start);
        });
    }
}

#[test]
fn an_ordered_break_waits_until_the_battle_is_over() {
    let g = Game::new(dragons());
    let b = g.bot(&[]);
    let start = b.now();
    b.ctl.set_hold(start + 3600.0);
    assert!(battle(&b, "farm", "dragon", [1, 2, 3]).unwrap().is_some());
    g.see(|w| {
        assert_eq!(w.place, Place::Village);
        assert!(w.now - start < 250.0, "{}", w.now - start);
    });
}

#[test]
fn each_hero_uses_his_ability_and_is_dropped_once() {
    let g = Game::new(dragons());
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    for h in ["hero_king", "hero_queen"] {
        assert_eq!(g.dropped(h).len(), 1);
        let used: Vec<f64> = g.see(|w| w.abilities.iter().filter(|a| a.1 == h).map(|a| a.0).collect());
        assert_eq!(used.len(), 1, "{h}");
        assert!(used[0] > g.dropped(h)[0].0);
    }
}

#[test]
fn a_strategy_hands_over_the_army_it_is_not_made_for() {
    let g = Game::new(dragons());
    assert_eq!(battle(&g.bot(&[]), "farm", "edragon", [0; 3]).unwrap().unwrap().strategy, "dragon");
    let g = Game::new(edragons());
    assert_eq!(battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap().unwrap().strategy, "edragon");
    assert_eq!(g.left(), Vec::<String>::new());
}

fn uses_up(strategies: &[&str], army: Vec<Card>) {
    for s in strategies {
        let g = Game::new(army.clone()).with(|w| w.ends_at = START + 130.0);
        let r = battle(&g.bot(&[]), "farm", s, [0; 3]).unwrap_or_else(|e| panic!("{s}: {e:?}"));
        assert!(r.is_some(), "{s}");
        assert_eq!(g.left(), Vec::<String>::new(), "{s}");
        g.see(|w| {
            assert!(!w.done.iter().any(|d| d == "end battle"), "{s}");
            assert!(w.drops.iter().all(|d| d.2 .1 < 712), "{s}: a drop on the cards");
        });
    }
}

#[test]
fn scripts_use_up_the_army() {
    assert!(STRATEGIES.contains(&"valkyrie") && STRATEGIES.contains(&"csv"));
    uses_up(&["csv", "valkyrie", "thrower"], edragons());
}

#[test]
fn any_army_is_used_up() {
    let odd = vec![card("troop_barb", 20), card("new_troop", 6), card("hero_warden", 0), card("spell_heal", 2), card("new_spell", 1)];
    uses_up(&["edragon", "dragon", "barch", "lootmax", "no_such_thing"], odd);
}

#[test]
fn loot_maxxing_uses_up_the_army() {
    uses_up(&["lootmax"], edragons());
}

#[test]
fn refused_troops_go_in_on_another_side() {
    // the usual side is all red
    let g = Game::new(dragons()).with(|w| w.accept = Box::new(|n, p| !n.starts_with("troop") || p.0 < 800));
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    assert_eq!(g.left(), Vec::<String>::new());
    let g = Game::new(dragons()).with(|w| w.accept = Box::new(|n, p| !n.starts_with("troop") || p.0 > 800));
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    assert_eq!(g.left(), Vec::<String>::new());
}

#[test]
fn a_troop_that_is_never_accepted_does_not_hold_up_the_battle() {
    let g = Game::new(dragons()).with(|w| w.accept = Box::new(|n, _| n != "troop_balloon"));
    assert!(battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap().is_some());
    assert_eq!(g.left(), ["troop_balloon"]);
}

#[test]
fn a_refused_hero_and_machine_go_in_elsewhere() {
    let g = Game::new(dragons()).with(|w| w.accept = Box::new(|n, p| !(n.starts_with("hero") || n.starts_with("siege")) || p.0 < 800));
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    assert_eq!(g.left(), Vec::<String>::new());
    let g = Game::new(dragons()).with(|w| w.accept = Box::new(|n, p| !(n.starts_with("hero") || n.starts_with("siege")) || p.0 > 800));
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    assert_eq!(g.left(), Vec::<String>::new());
}

fn reward_window(strategy: &str, times: &[f64]) {
    for at in times {
        let g = Game::new(dragons()).with(|w| {
            w.reward_at = Some((START + at, card("troop_barb", 5)));
            w.ends_at = START + 150.0;
        });
        battle(&g.bot(&[]), "farm", strategy, [0; 3]).unwrap();
        assert_eq!(g.left(), Vec::<String>::new(), "window after {at} s");
        assert!(g.see(|w| w.reward_at.is_none()), "window after {at} s");
    }
}

#[test]
fn a_reward_window_during_a_dragon_attack() {
    reward_window("dragon", &[2.0, 6.0, 40.0]);
}

#[test]
fn a_reward_window_during_a_script() {
    reward_window("valkyrie", &[2.0, 12.0]);
}

#[test]
fn a_reward_window_during_loot_maxxing() {
    reward_window("lootmax", &[2.0, 5.0, 9.0, 14.0, 40.0]);
}

#[test]
fn ends_early_only_when_that_is_wanted() {
    let run = |settings: &[(&str, serde_json::Value)], kind| {
        let g = Game::new(dragons()).with(|w| {
            w.ends_at = START + 170.0;
            w.shown = Some((START + 25.0, 58, 1));
        });
        let r = battle(&g.bot(settings), kind, "dragon", [0; 3]).unwrap().unwrap();
        assert_eq!(r.damage, Some(58));
        g.see(|w| w.done.iter().any(|d| d == "end battle").then_some(w.now - START))
    };
    let on = |k, v: i64| [("END_BATTLE_ENABLED", json!(true)), ("END_BATTLE_STARS", json!(0)), ("END_BATTLE_DAMAGE", json!(0)), ("END_BATTLE_NO_CHANGE_SECONDS", json!(0)), (k, json!(v))];
    assert_eq!(run(&[("END_BATTLE_STARS", json!(1))], "farm"), None, "switched off");
    assert_eq!(run(&on("END_BATTLE_STARS", 1), "war"), None, "never in a war");
    assert_eq!(run(&on("END_BATTLE_DAMAGE", 70), "farm"), None);
    for s in [on("END_BATTLE_STARS", 1), on("END_BATTLE_DAMAGE", 55)] {
        assert!((25.0..60.0).contains(&run(&s, "farm").expect("ended")));
    }
    assert!((50.0..90.0).contains(&run(&on("END_BATTLE_NO_CHANGE_SECONDS", 25), "farm").expect("ended")));
}

#[test]
fn loot_maxxing_ends_with_a_star_and_half_the_base() {
    let run = |damage, stars| {
        let g = Game::new(dragons()).with(|w| {
            w.ends_at = START + 170.0;
            w.shown = Some((START + 40.0, damage, stars));
        });
        battle(&g.bot(&[]), "farm", "lootmax", [0; 3]).unwrap();
        g.see(|w| w.done.iter().any(|d| d == "end battle").then_some(w.now - START))
    };
    assert!(run(58, 1).expect("ended") < 65.0);
    // without a star it goes on, until nothing changes any more
    assert!(run(58, 0).expect("ended") > 57.0);
    assert_eq!(run(30, 0), None);
}

#[test]
fn the_speed_button_is_not_tapped_for_ever() {
    let g = Game::new(dragons()).with(|w| w.paint_map(|m| {
        let t = core3::Img::load(&core3::paths::app("templates/fastforward.png")).unwrap();
        fill(m, (1468, 456, 1585, 579), [40, 40, 40]);
        core3::testing::paint(m, &t, (1478, 466));
    }));
    battle(&g.bot(&[]), "farm", "dragon", [0; 3]).unwrap();
    let taps = g.see(|w| w.done.iter().filter_map(|d| core3::testing::tapped(d)).filter(|p| (1478..1575).contains(&p.0) && (466..569).contains(&p.1)).count());
    assert!((1..=4).contains(&taps), "{taps}");
}

#[test]
fn a_battle_ended_by_the_user_has_no_result() {
    let g = Game::new(dragons());
    let b = g.bot(&[]);
    g.0.lock().unwrap().ends_at = START + 1e6;
    let g2 = g.clone();
    g2.0.lock().unwrap().village_at = Some(START + 60.0);
    assert!(battle(&b, "farm", "dragon", [0; 3]).unwrap().is_none());
    assert_eq!(b.stat(|s| s.attacks), 0);
}

#[test]
fn a_battle_without_an_end_is_given_up() {
    let g = Game::new(dragons()).with(|w| w.ends_at = START + 1e6);
    let r = battle(&g.bot(&[]), "farm", "dragon", [0; 3]);
    assert!(matches!(r, Err(Halt::Lost(_))), "{r:?}");
    assert!(g.see(|w| w.now) < START + 330.0);
}

#[test]
fn a_frozen_game_is_noticed_long_before_that() {
    let g = Game::new(dragons()).with(|w| {
        w.ends_at = START + 1e6;
        w.frozen = true;
    });
    let r = battle(&g.bot(&[]), "farm", "dragon", [0; 3]);
    assert!(matches!(&r, Err(Halt::Lost(why)) if why.contains("frozen")), "{r:?}");
    assert!(g.see(|w| w.now) < START + 120.0);
}

#[test]
fn war_battles_are_not_in_the_farm_statistics() {
    let g = Game::new(dragons());
    let b = g.bot(&[]);
    let r = battle(&b, "war", "dragon", [0; 3]).unwrap().unwrap();
    assert_eq!((r.kind.as_str(), r.stars, r.won), ("war", 2, [0; 3]));
    assert_eq!(b.stat(|s| s.attacks), 0);
}

#[test]
fn waves_keep_troops_for_the_end() {
    let g = Game::new(dragons()).with(|w| w.ends_at = START + 150.0);
    battle(&g.bot(&[("WAVES_ENABLED", json!(true)), ("WAVES_COUNT", json!(2)), ("WAVES_KEEP", json!(20)), ("WAVES_PAUSE", json!(6))]), "farm", "lootmax", [0; 3]).unwrap();
    assert_eq!(g.left(), Vec::<String>::new());
    let d = g.dropped("troop_dragon");
    let hero = g.dropped("hero_king")[0].0;
    assert!(d.iter().any(|t| t.0 < hero) && d.iter().any(|t| t.0 > hero), "some before the heroes, some after");
    assert!(d.windows(2).any(|w| w[1].0 - w[0].0 > 5.0), "a pause between the waves");
}

#[test]
fn abilities_are_left_alone_when_switched_off() {
    let g = Game::new(dragons());
    battle(&g.bot(&[("LOOTMAX_USE_ABILITIES", json!(false)), ("HERO_ABILITY_AGAIN", json!(false))]), "farm", "lootmax", [0; 3]).unwrap();
    assert_eq!(g.see(|w| w.abilities.clone()), []);
}

#[test]
fn a_missing_script_does_not_cost_the_battle() {
    let g = Game::new(dragons()).with(|w| w.ends_at = START + 120.0);
    let r = battle(&g.bot(&[("CSV_ATTACK_SCRIPT", json!("no such script"))]), "farm", "csv", [0; 3]).unwrap();
    assert_eq!(r.unwrap().stars, 2);
    assert_eq!(g.left(), Vec::<String>::new());
}
