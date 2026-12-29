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
    // the web page belongs to the program, whichever account is shown
    change("SMART_WEB_PASSWORD", json!("secret"), Some("b")).unwrap();
    assert_eq!(load(None).text("SMART_WEB_PASSWORD"), "secret");
    // a file another program holds is not replaced by the defaults
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let file = core3::paths::data("profiles/config.json");
        let before = std::fs::read(&file).unwrap();
        std::fs::write(&file, [&before[..], b" "].concat()).unwrap(); // changed from outside, so it has to be read again
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        assert_eq!(load(None).int("ATTACK_MIN_GOLD"), 3000);
        assert!(change("ATTACK_MIN_GOLD", json!(1), None).is_err());
        drop(held);
        assert_eq!(load(None).int("ATTACK_MIN_GOLD"), 3000);
        assert_eq!(std::fs::read(&file).unwrap().len(), before.len() + 1);
    }
}
