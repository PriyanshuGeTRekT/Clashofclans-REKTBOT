//! Clan Games challenges by name. A picture is called cg_goldgrab, cgarmy_dragon, cgspell_1_zap, cgsuper_witch or
//! cghero_king; some challenges have several (cg_destroyxbow, cg_destroyxbow2), which are one family.
use core3::{ocr, Config};
use std::collections::BTreeSet;

/// What the player ticks in "Which challenges", and its family.
pub const NAMES: [(&str, &str); 94] = [
    ("Gold Grab", "cg_goldgrab"), ("Elixir Grab", "cg_elixirgrab"), ("Dark Elixir Grab", "cg_darkgrab"),
    ("Gold Challenge", "cg_goldchallenge"), ("Elixir Challenge", "cg_elixirchallenge"),
    ("Dark Elixir Challenge", "cg_darkchallenge"), ("Star Collector", "cg_starcollector"), ("Speedy Stars", "cg_speedystars"),
    ("Winning Streak", "cg_winstreak"), ("Destruction", "cg_homedestrcution"), ("Building Breakdown", "cg_buildingsmasher"),
    ("Wall Smasher", "cg_wallsmasher"),
    ("Cannons", "cg_destroycannon"), ("Archer Towers", "cg_destroyarchertower"), ("Mortars", "cg_destroymortar"),
    ("Air Defenses", "cg_destroyairdefence"), ("Wizard Towers", "cg_destroywizardtower"), ("Air Sweepers", "cg_destroyairsweeper"),
    ("Hidden Teslas", "cg_destroytesla"), ("X-Bows", "cg_destroyxbow"), ("Inferno Towers", "cg_destroyinferno"),
    ("Scattershots", "cg_destroy_scattershot"), ("Builder's Huts", "cg_destroy_builderhut"), ("Army Camps", "cg_destroyarmycamp"),
    ("Laboratories", "cg_destroylab"), ("Spell Factories", "cg_destroyspell"), ("Dark Spell Factories", "cg_destroydarkspell"),
    ("Gold Mines", "cg_destroygoldpump"), ("Elixir Collectors", "cg_destroyelixirpump"), ("Dark Elixir Drills", "cg_darkpump"),
    ("Gold Storages", "cg_destroygoldstorage"), ("Elixir Storages", "cg_destroyelixirstorage"),
    ("Dark Elixir Storages", "cg_destroydarkstorage"), ("Clan Castles", "cg_lootcc"),
    ("Hero Hunter", "cg_herohunter"), ("King Hunter", "cg_kinghunter"), ("Queen Hunter", "cg_queenhunter"),
    ("Warden Hunter", "cg_wardenhunter"), ("Champion Hunter", "cg_championhunter"),
    ("Barbarian King", "cghero_king"), ("Archer Queen", "cghero_queen"), ("Grand Warden", "cghero_warden"),
    ("Minion Prince", "cghero_minion_prince"), ("Dragon Duke", "cghero_duke"),
    ("Barbarian", "cgarmy_barbarian"), ("Archer", "cgarmy_archer"), ("Giant", "cgarmy_giant"), ("Goblin", "cgarmy_goblin"),
    ("Wall Breaker", "cgarmy_wall_breaker"), ("Balloon", "cgarmy_balloon"), ("Wizard", "cgarmy_wizard"), ("Healer", "cgarmy_healer"),
    ("Dragon", "cgarmy_dragon"), ("P.E.K.K.A", "cgarmy_pekka"), ("Baby Dragon", "cgarmy_baby_dragon"), ("Miner", "cgarmy_miner"),
    ("Electro Dragon", "cgarmy_edragon"), ("Yeti", "cgarmy_yeti"), ("Minion", "cgarmy_minion"), ("Hog Rider", "cgarmy_hog_rider"),
    ("Valkyrie", "cgarmy_valkyrie"), ("Golem", "cgarmy_golem"), ("Witch", "cgarmy_witch"), ("Lava Hound", "cgarmy_lava_hound"),
    ("Bowler", "cgarmy_bowler"), ("Ice Golem", "cgarmy_ice_golem"), ("Headhunter", "cgarmy_head_hunter"),
    ("Lightning Spell", "cgspell_1_zap"), ("Healing Spell", "cgspell_2_heal"), ("Rage Spell", "cgspell_2_rage"),
    ("Jump Spell", "cgspell_2_jump"), ("Freeze Spell", "cgspell_1_freeze"), ("Clone Spell", "cgspell_3_clone"),
    ("Invisibility Spell", "cgspell_1_invisibility"), ("Poison Spell", "cgspell_1_poison"), ("Haste Spell", "cgspell_1_haste"),
    ("Skeleton Spell", "cgspell_1_skeleton"), ("Bat Spell", "cgspell_1_bat"),
    ("Super Barbarian", "cgsuper_barbarian"), ("Super Archer", "cgsuper_archer"), ("Super Giant", "cgsuper_giant"),
    ("Sneaky Goblin", "cgsuper_goblin"), ("Super Wall Breaker", "cgsuper_wall_breaker"), ("Rocket Balloon", "cgsuper_rocket_balloon"),
    ("Super Wizard", "cgsuper_wizard"), ("Super Dragon", "cgsuper_dragon"), ("Inferno Dragon", "cgsuper_inferno_dragon"),
    ("Super Miner", "cgsuper_miner"), ("Super Yeti", "cgsuper_yeti"), ("Super Hog Rider", "cgsuper_hog_rider"),
    ("Super Valkyrie", "cgsuper_valkyrie"), ("Super Witch", "cgsuper_witch"), ("Ice Hound", "cgsuper_ice_hound"),
    ("Super Bowler", "cgsuper_bowler"),
];

/// Any army finishes these in passing.
const PASSING: [&str; 10] = ["cg_goldgrab", "cg_elixirgrab", "cg_darkgrab", "cg_goldchallenge", "cg_elixirchallenge",
    "cg_darkchallenge", "cg_starcollector", "cg_homedestrcution", "cg_buildingsmasher", "cg_wallsmasher"];

pub fn family(picture: &str) -> String {
    let key = picture.trim().to_lowercase();
    if key.starts_with("cg_") { key.trim_end_matches(|c: char| c.is_ascii_digit()).into() } else { key }
}

/// 0 is easy, 3 can fail. A troop or spell challenge changes the army; a streak or a hunt for heroes can fail.
pub fn effort(picture: &str) -> i64 {
    let key = family(picture);
    let starts = |list: &[&str]| list.iter().any(|p| key.starts_with(p));
    if PASSING.contains(&key.as_str()) {
        0
    } else if starts(&["cg_destroy", "cg_darkpump", "cg_lootcc"]) {
        1
    } else if starts(&["cgarmy_", "cgspell_", "cgsuper_"]) {
        2
    } else {
        3
    }
}

/// The name for the log: cgspell_1_ice_block is "ice block".
pub fn short(picture: &str) -> String {
    let name = match picture.split_once('_') {
        Some(("cgspell", rest)) => rest.split_once('_').map_or(rest, |r| r.1).into(),
        Some(("cgsuper", rest)) => format!("super {rest}"),
        Some((_, rest)) => rest.to_string(),
        None => picture.into(),
    };
    name.replace('_', " ")
}

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(char::is_ascii_lowercase).collect()
}

/// The family of a name typed in any way: "pekka", "x bow", "cannon", "Balloons", "elixr grab".
fn meant(typed: &str) -> Option<&'static str> {
    let a = letters(typed);
    let exact = |s: &str| NAMES.iter().find(|(n, _)| letters(n) == s).map(|n| n.1);
    let forms = [Some(a.as_str()), a.strip_suffix('s'), a.strip_suffix("es")];
    if let Some(found) = forms.into_iter().flatten().find_map(exact) {
        return Some(found);
    }
    if a.len() < 3 {
        return None;
    }
    let words = |t: &str| t.split_whitespace().filter(|w| letters(w).len() >= 2).count();
    let mut best: Vec<(f64, &str)> = NAMES.iter().map(|(name, family)| {
        let b = letters(name);
        let score = if a.len().abs_diff(b.len()) > 3 { 0.0 } else { ocr::alike(&a, &b) };
        // a word more or less is another thing (Ice Golem), unless only the space got lost
        (if score >= 0.93 || words(typed) == words(name) { score } else { 0.0 }, *family)
    }).collect();
    best.sort_by(|x, y| y.0.total_cmp(&x.0));
    (best[0].0 >= 0.85 && best[0].0 - best[1].0 >= 0.05).then_some(best[0].1)
}

/// The families ticked in "Which challenges". None: nothing is ticked, so all of them. Names the bot does not know
/// allow nothing.
pub fn picked(c: &Config) -> Option<BTreeSet<&'static str>> {
    let names = c.names("CG_PICK");
    (!names.is_empty()).then(|| names.iter().filter_map(|n| meant(n)).collect())
}

/// Challenges an army fulfils as it is.
pub fn in_strategy(strategy: &str, picture: &str) -> bool {
    let list: &[&str] = match strategy {
        "edragon" => &["cgarmy_edragon", "cgarmy_balloon", "cgspell_1_freeze", "cgspell_2_rage"],
        "dragon" => &["cgarmy_balloon", "cgspell_1_freeze", "cgspell_2_rage"],
        "valkyrie" => &["cgarmy_valkyrie"],
        "thrower" => &["cgarmy_thrower", "cgarmy_healer", "cgspell_1_totem"],
        _ => &[],
    };
    list.contains(&picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_can_be_typed_in_any_way() {
        assert_eq!(meant("pekka"), Some("cgarmy_pekka"));
        assert_eq!(meant("x bow"), Some("cg_destroyxbow"));
        assert_eq!(meant("Cannon"), Some("cg_destroycannon"));
        assert_eq!(meant("Balloons"), Some("cgarmy_balloon"));
        assert_eq!(meant("Elixr Grab"), Some("cg_elixirgrab"));
        assert_eq!(meant("Dragon"), Some("cgarmy_dragon"));
        assert_eq!(meant("Ram Golem"), None);
        assert_eq!(meant("x"), None);
    }

    #[test]
    fn only_ticked_challenges() {
        let mut c = Config::default();
        assert!(picked(&c).is_none());
        c.set("CG_PICK", "Gold Grab, X-Bows");
        assert_eq!(picked(&c).unwrap().into_iter().collect::<Vec<_>>(), ["cg_destroyxbow", "cg_goldgrab"]);
        c.set("CG_PICK", "Something new");
        assert!(picked(&c).unwrap().is_empty(), "an unknown name does not mean everything");
    }

    #[test]
    fn families_and_effort() {
        assert_eq!(family("cg_destroyxbow2"), "cg_destroyxbow");
        assert_eq!(family("cgspell_1_zap"), "cgspell_1_zap");
        assert_eq!(["cg_goldgrab", "cg_destroylab1", "cgarmy_yeti", "cg_winstreak"].map(effort), [0, 1, 2, 3]);
        assert_eq!(short("cgspell_1_zap"), "zap");
        assert_eq!(short("cgsuper_ice_hound"), "super ice hound");
    }
}
