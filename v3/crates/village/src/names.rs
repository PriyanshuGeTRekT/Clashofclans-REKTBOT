//! The names in the game's upgrade lists, and which one a row or a window means.
//!
//! The text reader slips on the game's letters ("Ain Bomb", "MonolrtH"), so a name need not be read perfectly. But it has
//! to be clearly closer to one name than to all others: a Bomb is no Giant Bomb and a Dragon no Dragon Rider.
use core3::ocr::alike;
use regex_lite::{Captures, Regex};
use std::sync::OnceLock;

pub type Groups = &'static [(&'static str, &'static [&'static str])];

pub const HEROES: &[&str] = &["Barbarian King", "Archer Queen", "Minion Prince", "Grand Warden", "Royal Champion", "Dragon Duke"];

pub const BUILDINGS: Groups = &[
    ("Heroes", HEROES),
    ("Defenses", &[
        "Cannon", "Archer Tower", "Mortar", "Air Defense", "Wizard Tower", "Air Sweeper", "Hidden Tesla", "Bomb Tower", "X-Bow",
        "Inferno Tower", "Eagle Artillery", "Scattershot", "Builder's Hut", "Spell Tower", "Monolith", "Multi-Archer Tower",
        "Ricochet Cannon", "Multi-Gear Tower", "Firespitter", "Revenge Tower", "Super Wizard Tower", "Spiky Tower",
        "Firecracker Tower", "Crafting Station", "Guardian Shrine", "Smasher", "Longshot", "Logger"]),
    ("Army", &[
        "Army Camp", "Barracks", "Dark Barracks", "Squad Barracks", "Laboratory", "Spell Factory", "Dark Spell Factory",
        "Workshop", "Clan Castle", "Hero Hall", "Blacksmith", "Pet House"]),
    ("Resources", &[
        "Town Hall", "Gold Mine", "Elixir Collector", "Dark Elixir Drill", "Gold Storage", "Elixir Storage",
        "Dark Elixir Storage", "Helper Hut"]),
    ("Traps", &[
        "Bomb", "Spring Trap", "Giant Bomb", "Air Bomb", "Seeking Air Mine", "Skeleton Trap", "Tornado Trap", "Giga Bomb"]),
];

pub const RESEARCH: Groups = &[
    ("Troops", &[
        "Barbarian", "Archer", "Giant", "Goblin", "Wall Breaker", "Balloon", "Wizard", "Healer", "Dragon", "P.E.K.K.A",
        "Baby Dragon", "Miner", "Electro Dragon", "Yeti", "Dragon Rider", "Electro Titan", "Root Rider", "Thrower",
        "Meteor Golem", "Minion", "Hog Rider", "Valkyrie", "Golem", "Witch", "Lava Hound", "Bowler", "Ice Golem", "Headhunter",
        "Apprentice Warden", "Druid", "Furnace", "Ruin Witch"]),
    ("Spells", &[
        "Lightning Spell", "Healing Spell", "Rage Spell", "Jump Spell", "Freeze Spell", "Clone Spell", "Invisibility Spell",
        "Recall Spell", "Revive Spell", "Totem Spell", "Heroic Spell", "Poison Spell", "Earthquake Spell", "Haste Spell",
        "Skeleton Spell", "Bat Spell", "Overgrowth Spell", "Ice Block Spell", "Angry Spell"]),
    ("Siege machines", &[
        "Wall Wrecker", "Battle Blimp", "Stone Slammer", "Siege Barracks", "Log Launcher", "Flame Flinger", "Battle Drill",
        "Troop Launcher", "Sky Wagon"]),
    ("Squads", &[
        "Barch Squads", "Giant Wizard Squads", "Wall Breaker Squads", "Minion Squads", "Balloon Squads", "Golem Witch Squads",
        "Hog Rider Squads", "Miner Squads", "Healer Squads", "P.E.K.K.A Titan Squads", "Dragons Squads", "Baby Dragon Squads"]),
];

pub const PETS: Groups = &[("Pets", &[
    "L.A.S.S.I", "Electro Owl", "Mighty Yak", "Unicorn", "Frosty", "Diggy", "Poison Lizard", "Phoenix", "Spirit Fox",
    "Angry Jelly", "Sneezy", "Greedy Raven"])];

pub const EQUIPMENT: Groups = &[
    ("Barbarian King", &[
        "Barbarian Puppet", "Rage Vial", "Earthquake Boots", "Vampstache", "Giant Gauntlet", "Spiky Ball", "Snake Bracelet",
        "Stick Horse"]),
    ("Archer Queen", &[
        "Archer Puppet", "Invisibility Vial", "Giant Arrow", "Healer Puppet", "Frozen Arrow", "Magic Mirror", "Action Figure",
        "Monolith Arrow"]),
    ("Minion Prince", &[
        "Henchmen Puppet", "Dark Orb", "Metal Pants", "Noble Iron", "Dark Crown", "Meteor Staff", "Portal Pendant"]),
    ("Grand Warden", &[
        "Eternal Tome", "Life Gem", "Rage Gem", "Healing Tome", "Fireball", "Lavaloon Puppet", "Heroic Torch"]),
    ("Royal Champion", &[
        "Royal Gem", "Seeking Shield", "Hog Rider Puppet", "Haste Vial", "Rocket Spear", "Electro Boots", "Frost Flake"]),
    ("Dragon Duke", &[
        "Fire Heart", "Flame Blower", "Stun Blaster", "Electro Fangs", "Rocket Backpack", "Revenge Deck"]),
];

/// Highest wall level a list of levels can hold.
pub const WALL_LEVELS: u32 = 20;

const GOOD: f64 = 0.85; // names read with a slip or two: 0.857 and up
const SURE: f64 = 0.93; // from here on the number of words does not matter: a space got lost
const LEAD: f64 = 0.05; // ahead of the next best name

pub fn all(groups: Groups) -> Vec<&'static str> {
    groups.iter().flat_map(|g| g.1.iter().copied()).collect()
}

pub fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(char::is_ascii_lowercase).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name in a row ("Air Defense x 4 _") or a window ("Upgrade Ruin Witch to Level 42?").
fn bare(text: &str) -> String {
    static R: OnceLock<[Regex; 3]> = OnceLock::new();
    let [verb, level, count] = R.get_or_init(|| [
        r"(?i)^.{0,6}?\b(?:upgrade|supercharge)\b",
        r"(?i)\bto\b(?:\s+level.*|\W*)$|\s\(?level\b.*$",
        // how many there are
        r"(?i)(\w)\s+x[xk]?\s*\S{0,3}\W*\S{0,2}\s*$",
    ].map(|p| Regex::new(p).expect("fixed pattern")));
    let t = one_line(text);
    let t = verb.replace(&t, "");
    let t = level.replace(&t, "");
    count.replace(&t, |c: &Captures| c[1].to_string()).into_owned()
}

fn score(title: &str, name: &str) -> f64 {
    let (a, b) = (letters(title), letters(name));
    if a.len() < 3 || a.len().abs_diff(b.len()) > 3 {
        return 0.0;
    }
    let words = |t: &str| t.split_whitespace().filter(|w| letters(w).len() >= 2).count();
    let s = alike(&a, &b);
    // a word more or less is another thing (Ice Wizard, Red Dragon), not a name that was read badly
    if s >= SURE || words(title) == words(name) { s } else { 0.0 }
}

fn closest<S: AsRef<str>>(title: &str, known: &[S]) -> Option<String> {
    let (mut best, mut second) = ((0.0, None), 0.0);
    for name in known {
        let s = score(title, name.as_ref());
        if s > best.0 {
            second = best.0;
            best = (s, Some(name.as_ref()));
        } else if s > second {
            second = s;
        }
    }
    best.1.filter(|_| best.0 >= GOOD && best.0 - second >= LEAD).map(String::from)
}

/// The chosen names of a setting, spelled as in the list: "pekka", "x bow" and "cannons" mean P.E.K.K.A, X-Bow and
/// Cannon. What the list does not know (a new building) stays as it was typed.
pub fn wanted(known: &[&str], typed: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for word in typed {
        let a = letters(word);
        let mut forms = vec![a.as_str()];
        if a.ends_with('s') {
            forms.extend([1, 2].iter().filter_map(|n| a.get(..a.len().checked_sub(*n)?))); // Cannons, Witches
        }
        let name = forms.iter().find_map(|f| known.iter().find(|n| !f.is_empty() && letters(n) == *f)).map(|n| n.to_string())
            .or_else(|| closest(word, known)).unwrap_or_else(|| word.clone());
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out
}

/// The name out of `known` that a text means. `picture`: rows with a wide picture, a corner of which can be read as a
/// word ("Cag, SNEEZY"). Not for the other lists: an unknown "Ram Golem" must not become a Golem.
pub fn identify<S: AsRef<str>>(text: &str, known: &[S], picture: bool) -> Option<String> {
    let text = one_line(text);
    closest(&bare(&text), known).or_else(|| {
        let (first, rest) = text.split_once(' ')?;
        (picture && letters(first).len() <= 3).then(|| identify(rest, known, true)).flatten()
    })
}

/// Is one of these words in the text, a slip of the text reader ("TOoWeR") allowed?
pub fn mentions(text: &str, words: &[String]) -> bool {
    let t = letters(text);
    words.iter().map(|w| letters(w)).filter(|w| !w.is_empty()).any(|w| {
        t.contains(&w) || (w.len() >= 4 && t.len() >= w.len()
            && (0..=t.len() - w.len()).any(|i| alike(&w, &t[i..(i + w.len() + 1).min(t.len())]) >= 0.8))
    })
}

/// Which wall levels may be upgraded.
#[derive(Clone, Debug, PartialEq)]
pub enum Levels {
    Every,
    /// Empty when the setting holds something, but no level: then no wall is paid for.
    Only(Vec<u32>),
}

impl Levels {
    /// "15, 16", "15-17" or a number.
    pub fn parse(text: &str) -> Levels {
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"(\d+)(?:\.0+)?(?:\s*-\s*(\d+)(?:\.0+)?)?").expect("fixed pattern"));
        let mut levels: Vec<u32> = r.captures_iter(text).flat_map(|c| {
            let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
            let first = n(1).unwrap_or(0);
            first.max(1)..=n(2).unwrap_or(first).min(WALL_LEVELS)
        }).collect();
        levels.sort_unstable();
        levels.dedup();
        if levels.is_empty() && text.trim_matches([' ', ',', '[', ']', '"']).is_empty() { Levels::Every } else { Levels::Only(levels) }
    }

    pub fn allow(&self, level: u32) -> bool {
        match self {
            Levels::Every => true,
            Levels::Only(l) => l.contains(&level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_windows() {
        let b = all(BUILDINGS);
        let name = |t: &str| identify(t, &b, false);
        assert_eq!(name("Air Defense x 4 _").as_deref(), Some("Air Defense"));
        assert_eq!(name("SPRiIng TRap x &").as_deref(), Some("Spring Trap"));
        assert_eq!(name("MonolrtH").as_deref(), Some("Monolith"));
        assert_eq!(name("Ain Bomb").as_deref(), Some("Air Bomb"));
        assert_eq!(name("Bomb x 4").as_deref(), Some("Bomb"));
        assert_eq!(name("X-Bow").as_deref(), Some("X-Bow"));
        let r = all(RESEARCH);
        let lab = |t: &str| identify(t, &r, false);
        assert_eq!(lab("Upgrade Ruin Witch to Level 42?").as_deref(), Some("Ruin Witch"));
        assert_eq!(lab("Dragon Rider").as_deref(), Some("Dragon Rider"));
        assert_eq!(lab("Electro Dragon").as_deref(), Some("Electro Dragon"));
        assert_eq!(lab("Ice Wizard"), None);
        assert_eq!(lab("Ram Golem"), None);
        assert_eq!(identify("Cag, SNEEZY", &all(PETS), true).as_deref(), Some("Sneezy"));
        assert_eq!(identify("i. Frosty", &all(PETS), true).as_deref(), Some("Frosty"));
    }

    #[test]
    fn typed_names() {
        let typed = ["pekka", "witches", "x bow", "Mega Thing"].map(String::from);
        assert_eq!(wanted(&all(RESEARCH), &typed[..2]), ["P.E.K.K.A", "Witch"]);
        assert_eq!(wanted(&all(BUILDINGS), &typed[2..]), ["X-Bow", "Mega Thing"]);
        assert!(mentions("ARCHER TOoWeR x 3", &["tower".into()]));
        assert!(!mentions("Cannon", &["tower".into(), "".into()]));
    }

    #[test]
    fn wall_levels() {
        assert_eq!(Levels::parse(""), Levels::Every);
        assert_eq!(Levels::parse(" , "), Levels::Every);
        assert_eq!(Levels::parse("15-17, 3"), Levels::Only(vec![3, 15, 16, 17]));
        assert_eq!(Levels::parse("15.0"), Levels::Only(vec![15]));
        // something that holds no level: better no walls than all of them
        assert_eq!(Levels::parse("none"), Levels::Only(vec![]));
        assert_eq!(Levels::parse("99"), Levels::Only(vec![]));
        assert!(!Levels::parse("99").allow(20) && Levels::Every.allow(7));
    }
}
