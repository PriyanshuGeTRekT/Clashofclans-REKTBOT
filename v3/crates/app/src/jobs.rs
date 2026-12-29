//! What the window shows about the jobs: when each is due next, the builders, the Clan Games.
use core3::Bot;
use serde_json::{json, Map, Value};

/// (job in the window, its setting, how the bot calls its timer)
const TIMERS: &[(&str, &str, &str)] = &[
    ("collect", "COLLECT_RESOURCES", "collect"), ("helpers", "HELPER_HUT_ENABLED", "helpers"), ("supertroops", "SUPER_TROOP_ENABLED", "supertroops"),
    ("obstacles", "REMOVE_OBSTACLES", "obstacles"), ("treasury", "TREASURY_COLLECT", "treasury"), ("medals", "RAID_MEDALS_BUY", "trader"),
    ("events", "CLAIM_EVENT_REWARDS", "rewards"), ("donate", "DONATE_ENABLED", "donate"), ("buildings", "AUTO_UPGRADE_BUILDINGS", "upgrades builders"),
    ("lab", "AUTO_UPGRADE_LAB", "upgrades lab"), ("pets", "AUTO_UPGRADE_PETS", "upgrades pets"), ("equipment", "AUTO_UPGRADE_EQUIPMENT", "upgrades equipment"),
    ("walls", "UPGRADE_WALLS", "walls "), ("builderbase", "BB_ATTACKS_ENABLED", "builder base"), ("clangames", "CLAN_GAMES", "clan_games"),
    ("capital", "CAPITAL_RAIDS_ENABLED", "capital_raids"), ("forge", "FORGE_COLLECT", "forge_collect"), ("war", "WAR_ATTACKS_ENABLED", "war"),
];

/// Seconds since 1970 for every job that is switched on; 0 = in the next round.
pub fn next(b: &Bot) -> Value {
    let c = b.cfg();
    TIMERS.iter().filter(|(_, setting, _)| c.on(setting)).map(|(job, _, timer)| (job.to_string(), Value::from(b.next_like(timer).unwrap_or(0.0))))
        .collect::<Map<_, _>>().into()
}

pub fn builders(b: &Bot) -> Value {
    let me = b.account().unwrap_or_default();
    village::timers::list().into_iter().filter(|t| t.account == me).flat_map(|t| t.items)
        .filter_map(|(name, at)| Some(json!({ "name": if name.is_empty() { "Builder".into() } else { name }, "at": at? }))).collect()
}

pub fn clan_games(b: &Bot) -> Value {
    clan::games::status(b).map_or(Value::Null, |s| json!({ "state": s.state, "challenge": s.challenge, "points": s.points, "next": s.next_look }))
}
