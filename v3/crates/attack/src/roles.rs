//! What every troop and spell is good for: in which order troops go in, when and where a spell is cast.

/// Troops go in in this order: tanks first, support last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Role {
    AirTank,
    Tank,
    WallBreaker,
    Air,
    Melee,
    Swarm,
    Ranged,
    Healer,
}

const ROLES: [(Role, &[&str]); 7] = [
    (Role::AirTank, &["troop_lava_hound", "troop_ice_hound", "event_lavaloon"]),
    (Role::Tank, &[
        "troop_giant", "troop_super_giant", "troop_golem", "troop_pekka", "troop_yeti", "troop_titan", "troop_meteor_golem",
        "troop_root_rider", "event_yetiundertaker", "event_icegolem", "event_witchgolem", "event_giantgiant", "event_mecha",
        "event_elephantrider",
    ]),
    (Role::WallBreaker, &["troop_wall_breaker", "troop_super_wall_breaker", "event_ramrider"]),
    (Role::Healer, &["troop_healer"]),
    (Role::Air, &[
        "troop_dragon", "troop_bdragon", "troop_edragon", "troop_super_dragon", "troop_inferno_dragon", "troop_dragon_rider",
        "troop_balloon", "troop_rocket_balloon", "troop_minion", "troop_super_minion", "event_azuredragon",
        "event_skeletonbarrel", "event_goldendragon", "event_iceminion",
    ]),
    (Role::Swarm, &[
        "troop_archer", "troop_barbarian", "troop_goblin", "troop_sneaky_goblin", "troop_super_archer",
        "troop_super_barbarian", "event_goblin", "event_barcher", "event_pumpkinbarbarian",
    ]),
    (Role::Ranged, &[
        "troop_wizard", "troop_super_wizard", "troop_witch", "troop_super_witch", "troop_bowler", "troop_super_bowler",
        "troop_furnace", "troop_head_hunter", "troop_druid", "troop_thrower", "troop_ruin_witch", "event_partywizard",
        "event_yeeter", "event_broomwitch", "event_giantthrower", "event_totemthrower", "event_hogwizard",
        "event_firecracker",
    ]),
];

/// Everything else, also a card without a picture, fights hand to hand.
pub fn role(name: &str) -> Role {
    ROLES.iter().find(|(_, names)| names.contains(&name)).map_or(Role::Melee, |r| r.0)
}

impl Role {
    /// px along the edge the troops are spread over
    pub fn width(self) -> f64 {
        match self {
            Role::AirTank => 120.0,
            Role::Tank => 140.0,
            Role::WallBreaker => 70.0,
            Role::Air => 360.0,
            Role::Melee => 240.0,
            Role::Swarm => 420.0,
            Role::Ranged => 300.0,
            Role::Healer => 100.0,
        }
    }

    /// Seconds before the next role follows, so tanks take the first shots.
    pub fn lead(self) -> f64 {
        match self {
            Role::Tank | Role::AirTank => 1.5,
            Role::WallBreaker => 1.0,
            _ => 0.0,
        }
    }

    pub fn title(self) -> &'static str {
        ["air tank", "tank", "wall breaker", "air", "melee", "swarm", "ranged", "healer"][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aim {
    /// where the troops are by then
    Troops,
    /// in front of them: the defences they reach next
    Ahead,
    /// the Town Hall
    Core,
}

/// When and where a spell is cast.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpellPlan {
    pub aim: Aim,
    /// seconds after the troops for the first one, and between two
    pub first: f64,
    pub gap: f64,
    /// px ahead of the troops
    pub depth: f64,
}

pub fn spell_plan(name: &str) -> SpellPlan {
    let (aim, first, gap, depth) = match name.trim_start_matches("spell_") {
        "clone" => (Aim::Troops, 0.5, 0.8, 0.0),
        "haste" => (Aim::Troops, 3.0, 5.0, 0.0),
        "rage" | "angry" => (Aim::Troops, 5.0, 6.0, 0.0),
        "heal" => (Aim::Troops, 7.0, 6.0, 0.0),
        "revive" => (Aim::Troops, 16.0, 8.0, 0.0),
        "recall" => (Aim::Troops, 18.0, 6.0, 0.0),
        "jump" => (Aim::Ahead, 4.0, 6.0, 90.0),
        "invis" => (Aim::Ahead, 9.0, 5.0, 40.0),
        "overgrowth" => (Aim::Ahead, 7.0, 8.0, 170.0),
        "freeze" | "iceblock" => (Aim::Ahead, 8.0, 6.0, 140.0),
        "totem" | "yellowcard" => (Aim::Ahead, 8.0, 6.0, 120.0),
        "poison" => (Aim::Ahead, 9.0, 6.0, 150.0),
        "skeleton" => (Aim::Ahead, 8.0, 5.0, 150.0),
        "equake" => (Aim::Core, 1.0, 0.3, 0.0),
        "zap" => (Aim::Core, 2.0, 0.3, 0.0),
        "birthdayboom" => (Aim::Core, 3.0, 1.0, 0.0),
        "bats" => (Aim::Core, 9.0, 4.0, 0.0),
        _ => (Aim::Troops, 6.0, 5.0, 0.0),
    };
    SpellPlan { aim, first, gap, depth }
}
