//! The time of the next visit is kept in a file. A program of its own: the other tests write to that file too.
mod common;
use common::{bot_on, Village};
use serde_json::json;
use village::builder;

#[test]
fn a_restarted_bot_knows_when_to_go_again() {
    let v = Village::new(vec![]);
    let start = |account: &str| {
        let b = bot_on(v.clone(), &[]);
        b.set_account(Some(account));
        let mut cfg = (*b.cfg()).clone();
        cfg.set("BB_ATTACKS_ENABLED", json!(true));
        b.set_cfg(cfg);
        b
    };
    let (one, two) = (start("one"), start("two"));
    assert!(builder::due(&one) && builder::due(&two));
    // there is no boat here, but the time of the next visit is set all the same
    builder::run(&one, None).ok().unwrap();
    builder::run(&two, None).ok().unwrap();
    assert!(!builder::due(&start("one")) && !builder::due(&start("two")), "neither wiped out the other");
    assert!(builder::due(&start("three")));
}
