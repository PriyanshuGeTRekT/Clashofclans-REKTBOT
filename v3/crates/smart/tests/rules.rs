//! Rules that need no screen.
use core3::{config, Config, Stats};
use serde_json::{json, Value};
use smart::{economy, goals, ledger, schedule};

fn settings(list: &[(&str, Value)]) -> Config {
    let mut c = Config::default();
    list.iter().for_each(|(k, v)| c.set(k, v.clone()));
    c
}

fn wants(text: &str) -> Vec<(String, Value)> {
    goals::propose(text, &Config::default()).into_iter().map(|c| (c.key, c.value)).collect()
}

fn pairs(list: &[(&str, Value)]) -> Vec<(String, Value)> {
    list.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

#[test]
fn goals_become_settings() {
    assert_eq!(wants("save 5k dark, stop after 3 hours, only play at night, upgrade walls"), pairs(&[
        ("ATTACK_MIN_DARK", json!(5000)), ("END_CONDITIONS_ENABLED", json!(true)), ("END_AFTER_HOURS", json!(3)),
        ("SCHED_ACTIVE_HOURS_ENABLED", json!(true)), ("SCHED_START_HOUR", json!(22)), ("SCHED_END_HOUR", json!(7)), ("UPGRADE_WALLS", json!(true))]));
    assert_eq!(wants("play between 9 am and 11 pm"), pairs(&[("SCHED_ACTIVE_HOURS_ENABLED", json!(true)), ("SCHED_START_HOUR", json!(9))]),
        "23 is the usual end already");
    assert_eq!(wants("1.5m gold but no more than 40 attacks").first(), Some(&("ATTACK_MIN_GOLD".to_string(), json!(1_500_000))));
    assert_eq!(wants("stop after 40 attacks"), pairs(&[("END_CONDITIONS_ENABLED", json!(true)), ("END_AFTER_ATTACKS", json!(40))]));
    // commas inside a number
    assert_eq!(wants("at least 5,000 dark, 1,5m elixir"), pairs(&[("ATTACK_MIN_DARK", json!(5000)), ("ATTACK_MIN_ELIXIR", json!(1_500_000))]));
    // limits of the setting
    assert_eq!(wants("900m dark"), pairs(&[("ATTACK_MIN_DARK", json!(50_000))]));
}

#[test]
fn goals_understand_no() {
    let c = settings(&[("UPGRADE_WALLS", true.into()), ("DONATE_ENABLED", true.into()), ("AUTO_UPGRADE_BUILDINGS", true.into())]);
    let got: Vec<_> = goals::propose("don\u{2019}t upgrade walls. never donate and stop upgrading buildings", &c).into_iter().map(|c| (c.key, c.value)).collect();
    assert_eq!(got, pairs(&[("UPGRADE_WALLS", json!(false)), ("DONATE_ENABLED", json!(false)), ("AUTO_UPGRADE_BUILDINGS", json!(false))]));
    // these settings prevent something, so "no" and "don't" ask for them
    assert_eq!(wants("don't waste loot, no idle builders, no hero upgrades during a war"), pairs(&[("SMART_SPEND_AWARE", json!(true)),
        ("SMART_NEVER_IDLE", json!(true)), ("SMART_WAR_AWARE_HEROES", json!(true))]));
    assert_eq!(wants("play the builder base"), pairs(&[("BB_ATTACKS_ENABLED", json!(true))]), "that is no wish to upgrade buildings");
}

#[test]
fn goals_say_what_they_did_not_understand() {
    let p = goals::read("win the lottery, upgrade walls", &Config::default());
    assert!(p.understood && p.changes.len() == 1 && p.summary.contains("Not understood: \"win the lottery\""), "{p:?}");
    let p = goals::read("telegram token 123", &Config::default());
    assert!(!p.understood && p.changes.is_empty());
    // every setting a goal can change exists
    for text in ["lab, pets, equipment, collect, obstacles, rewards, donate, requests, clan games, capital, loot max, xp, breaks, replay"] {
        assert_eq!(wants(text).len(), 14);
        wants(text).iter().for_each(|(k, _)| assert!(config::setting(k).is_some(), "{k}"));
    }
}

#[test]
fn hours_over_midnight() {
    let c = |a: i64, b: i64| settings(&[("SCHED_ACTIVE_HOURS_ENABLED", true.into()), ("SCHED_START_HOUR", a.into()), ("SCHED_END_HOUR", b.into())]);
    let hours = |c: &Config| (0..24).filter(|h| schedule::active_hour(c, *h)).count();
    assert_eq!((hours(&c(8, 23)), hours(&c(22, 7)), hours(&c(5, 5))), (15, 9, 24));
    assert!(schedule::active_hour(&c(22, 7), 6) && !schedule::active_hour(&c(22, 7), 7));
    assert_eq!(hours(&Config::default()), 24);
}

#[test]
fn ends_when_the_wanted_amount_is_there() {
    let s = Stats { started: 1000.0, attacks: 12, gold: 5_000_000, ..Default::default() };
    let end = |key: &str, v: i64| schedule::wanted_end(&settings(&[("END_CONDITIONS_ENABLED", true.into()), (key, v.into())]), &s, 1000.0 + 7200.0);
    assert_eq!(end("END_AFTER_ATTACKS", 12).as_deref(), Some("12 attacks done"));
    assert_eq!(end("END_AFTER_ATTACKS", 13), None);
    assert_eq!(end("END_AFTER_HOURS", 2).as_deref(), Some("2 hours played"));
    assert_eq!(end("END_AFTER_HOURS", 3), None);
    assert_eq!(end("END_AFTER_GOLD", 5_000_000).as_deref(), Some("5,000,000 gold gained"));
    assert_eq!(end("END_AFTER_DARK", 0), None, "0 means off");
    assert_eq!(schedule::wanted_end(&settings(&[("END_AFTER_ATTACKS", 1.into())]), &s, 0.0), None, "the switch is off");
}

#[test]
fn searches_on_only_when_that_pays() {
    let c = |attack_seconds| economy::Costs { bonus: 0.0, taken: 1.0, attack_seconds, next_seconds: 5.0, next_gold: 0.0 };
    // half of the bases hold ten times as much
    let values: Vec<f64> = (0..40).map(|i| if i % 2 == 0 { 100_000.0 } else { 1_000_000.0 }).collect();
    let r = economy::best_rule(values.clone(), &c(200.0), 15.0).unwrap();
    assert_eq!((r.cutoff, r.skips), (1_000_000.0, 1.0));
    assert!((r.per_hour - 1_000_000.0 / 205.0 * 3600.0).abs() < 1.0 && r.per_hour > r.per_hour_all);
    // at most so many Nexts, and never a search for the one lucky base
    assert_eq!(economy::best_rule(values, &c(200.0), 0.5).unwrap().cutoff, 100_000.0);
    let mut lucky = vec![100_000.0; 38];
    lucky.extend([9e9, 9e9]);
    assert_eq!(economy::best_rule(lucky, &c(200.0), 60.0).unwrap().cutoff, 100_000.0);
    assert_eq!(economy::best_rule(vec![], &c(1.0), 1.0), None);
    assert_eq!(economy::worth([10, 20, 3], [true, false, false], 60.0), 200.0);
}

#[test]
fn the_ledger_knows_what_adds_up() {
    let a = |stars, offer, won| ledger::Attack { stars, offer: Some(offer), won, flagged: false };
    let base = [500_000, 400_000, 3000];
    let known = [a(3, base, [700_200, 600_000, 3500]), a(3, base, [699_900, 600_000, 3500]), a(3, base, base), a(1, base, [999_999, 0, 0])];
    let bonus = ledger::bonus(&known);
    assert_eq!(bonus, [200_000, 200_000, 500]);
    assert_eq!(ledger::bonus(&known[..1]), [0, 0, 0], "once is not enough");
    let check = |stars, won| ledger::check(Some(base), stars, won, bonus);
    assert!(check(3, [700_000, 600_000, 3500]).is_empty());
    assert_eq!(check(3, [70_000, 600_000, 3500]), ["gold: won 70,000 but the base offered 500,000 (3 stars take it all)"]);
    assert_eq!(check(3, [500_000, 600_000, 3500]), ["gold: bonus of 200,000 is missing"]);
    assert_eq!(check(3, [700_000, 650_000, 3500]), ["elixir: bonus reads 250,000, expected 200,000"]);
    assert!(check(1, [300_000, 200_000, 100]).is_empty());
    assert_eq!(check(1, [900_000, 0, 0]), ["gold: won 900,000, more than base 500,000 + bonus 200,000"]);
    assert!(ledger::check(None, 3, [1, 1, 1], bonus).is_empty());
}
