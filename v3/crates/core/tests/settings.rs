//! One test: it works on files, step after step.
use core3::config::*;
use core3::testing::use_repo;
use serde_json::json;

#[test]
fn main_settings_reach_every_account_without_its_own() {
    use_repo();
    let main = load(None);
    assert_eq!(main.get("ATTACK_MIN_GOLD"), default_of("ATTACK_MIN_GOLD"));
    load(Some("a"));
    load(Some("b"));
    change("ATTACK_MIN_GOLD", json!(111), Some("a")).unwrap();
    change("ATTACK_MIN_GOLD", json!(222), None).unwrap();
    assert_eq!(load(Some("a")).int("ATTACK_MIN_GOLD"), 111, "its own value stays");
    assert_eq!(load(Some("b")).int("ATTACK_MIN_GOLD"), 222);
    assert_eq!(own_settings("a").len(), 1);
    reset_account("a").unwrap();
    assert_eq!(load(Some("a")).int("ATTACK_MIN_GOLD"), 222);
    assert_eq!(accounts(), ["a", "b"]);
    // a damaged file is kept and does not stop the bot
    let file = core3::paths::data("profiles/a/config.json");
    std::fs::write(&file, "{ broken").unwrap();
    assert_eq!(load(Some("a")).int("ATTACK_MIN_GOLD"), 222);
    assert_eq!(std::fs::read_to_string(file.with_extension("json.damaged")).unwrap(), "{ broken");
    // numbers written as text, as older versions did
    change("ATTACK_MIN_GOLD", json!("3000"), None).unwrap();
    assert_eq!(load(None).int("ATTACK_MIN_GOLD"), 3000);
}
