//! Attacks: from the base on the screen, over the result, to the village again.
mod air;
pub mod around;
pub mod bar;
mod battle;
pub mod csv;
mod drops;
pub mod fight;
pub mod finish;
pub mod geometry;
mod lootmax;
pub mod ranked;
pub mod redline;
pub mod roles;
pub mod script;
pub mod speed;
pub mod spells;
pub mod war;
pub mod waves;

pub use battle::battle;

/// What can be chosen in the settings. Loot Maxxing ("lootmax") has a switch of its own.
pub const STRATEGIES: &[&str] = &["edragon", "dragon", "csv", "valkyrie", "sminion", "sbarb", "barch", "thrower"];
