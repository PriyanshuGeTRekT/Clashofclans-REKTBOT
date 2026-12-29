//! The names to tick in "Choose" windows, each with a picture where there is one.
use core3::paths;
use serde_json::{json, Value};
use village::names;

/// Names whose picture is called something else in templates/tabs.
const PICTURES: &[(&str, &str)] = &[
    ("Barbarian King", "hero_king"), ("Archer Queen", "hero_queen"), ("Minion Prince", "hero_prince"), ("Grand Warden", "hero_warden"),
    ("Royal Champion", "hero_rc"), ("Dragon Duke", "hero_duke"), ("Baby Dragon", "troop_bdragon"), ("Electro Dragon", "troop_edragon"),
    ("Electro Titan", "troop_titan"), ("Headhunter", "troop_head_hunter"), ("Apprentice Warden", "troop_warden_prince"),
    ("Lightning Spell", "spell_zap"), ("Healing Spell", "spell_heal"), ("Invisibility Spell", "spell_invis"),
    ("Earthquake Spell", "spell_equake"), ("Bat Spell", "spell_bats"), ("Ice Block Spell", "spell_iceblock"), ("Battle Blimp", "siege_blimp"),
    ("Stone Slammer", "siege_slammer"), ("Siege Barracks", "siege_barracks"), ("Flame Flinger", "siege_flame"),
    ("Battle Drill", "siege_drill"), ("Troop Launcher", "siege_launcher"), ("Sky Wagon", "siege_wagon"),
    ("Log Launcher", "siege_loglauncher"), ("Wall Wrecker", "siege_wrecker"),
];

fn there(path: String) -> Option<String> {
    paths::app(&path).is_file().then_some(path)
}

fn picture(name: &str, research: bool) -> Option<String> {
    let low: String = name.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || *c == ' ').collect();
    let words: Vec<&str> = low.split_whitespace().collect();
    there(format!("assets/upgrades/{}.png", words.concat()))
        .or_else(|| PICTURES.iter().find(|p| p.0 == name).and_then(|p| there(format!("templates/tabs/{}.png", p.1))))
        .or_else(|| research.then(|| there(if words.last() == Some(&"spell") {
            format!("templates/tabs/spell_{}.png", words[0])
        } else {
            format!("templates/tabs/troop_{}.png", words.join("_"))
        })).flatten())
}

fn title(key: &str) -> String {
    key.split('_').filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

/// Pictures in a folder of templates whose name begins like this: (what the setting calls it, title, picture)
fn pictures(folder: &str, start: &str, keep_start: bool) -> Vec<Value> {
    let mut files: Vec<String> = std::fs::read_dir(paths::app(folder)).into_iter().flatten().flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".png").filter(|n| n.starts_with(start)).map(String::from)).collect();
    files.sort();
    files.iter().map(|f| {
        let short = &f[start.len()..];
        json!({ "name": if keep_start { f } else { short }, "title": nice(f, short), "pic": format!("{folder}/{f}.png") })
    }).collect()
}

/// The name of a picture as the game writes it, where a list has it.
fn nice(file: &str, short: &str) -> String {
    if let Some((name, _)) = PICTURES.iter().find(|p| p.1 == file) {
        return name.trim_end_matches(" Spell").into();
    }
    if file == "troop_pekka" { "P.E.K.K.A".into() } else { title(short) }
}

fn groups(groups: names::Groups, research: bool) -> Value {
    groups.iter().map(|(head, all)| json!([head, all.iter().map(|n| json!({ "name": n, "pic": picture(n, research) })).collect::<Vec<_>>()])).collect()
}

/// `free`: names the list does not know can be typed in.
pub fn of(key: &str) -> Option<Value> {
    let (free, groups) = match key {
        "UPGRADE_PICK_BUILDINGS" => (true, groups(names::BUILDINGS, false)),
        "UPGRADE_PICK_LAB" => (true, groups(names::RESEARCH, true)),
        "UPGRADE_PICK_PETS" => (true, groups(names::PETS, false)),
        "UPGRADE_PICK_EQUIPMENT" => (true, groups(names::EQUIPMENT, false)),
        "WALL_LEVELS" => (false, json!([["", (1..=names::WALL_LEVELS).map(|n| json!({
            "name": n.to_string(), "title": format!("Level {n}"), "pic": there(format!("templates/walls/lvl{n}.png")) })).collect::<Vec<_>>()]])),
        "RAID_MEDALS_PICK" => (false, goods()),
        "CG_PICK" => (false, challenges()),
        "SUPER_TROOPS" => (false, json!([["", pictures("templates/supertroop", "card_", false)]])),
        "DONATE_TROOPS" => (false, json!([
            ["Troops", pictures("templates/tabs", "troop_", true)], ["Spells", pictures("templates/tabs", "spell_", true)],
            ["Siege machines", pictures("templates/tabs", "siege_", true).into_iter().filter(|v| v["name"] != "siege_none").collect::<Vec<_>>()],
        ])),
        _ => return None,
    };
    Some(json!({ "free": free, "groups": groups }))
}

fn goods() -> Value {
    let group = |head: &str, some: &[&str]| json!([head, some.iter().map(|n| json!({
        "name": n, "pic": there(format!("assets/trader/{}.png", n.to_lowercase().replace(' ', ""))) })).collect::<Vec<_>>()]);
    let g = &chores::trader::GOODS;
    json!([group("Ores", &g[..3]), group("Magic items", &g[3..9]), group("Resources", &g[9..12]), group("Builder Base", &g[12..])])
}

fn challenges() -> Value {
    let kind = |family: &str| match family {
        f if f.starts_with("cgarmy_") => "Troops",
        f if f.starts_with("cgspell_") => "Spells",
        f if f.starts_with("cgsuper_") => "Super Troops",
        f if f.starts_with("cghero_") || f.ends_with("hunter") => "Heroes",
        f if f.starts_with("cg_destroy") || f == "cg_darkpump" || f == "cg_lootcc" => "Destroy buildings",
        _ => "Loot and battles",
    };
    ["Loot and battles", "Destroy buildings", "Heroes", "Troops", "Spells", "Super Troops"].iter().map(|head| {
        let some: Vec<Value> = clan::challenges::NAMES.iter().filter(|(_, f)| kind(f) == *head)
            .map(|(n, f)| json!({ "name": n, "pic": there(format!("templates/clangames/{f}.png")) })).collect();
        json!([head, some])
    }).collect()
}
