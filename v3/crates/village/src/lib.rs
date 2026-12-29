//! What the bot does with the village besides attacking: upgrades, walls, the times of the builders, the Builder Base.
mod battle;
pub mod builder;
mod cart;
pub mod menu;
pub mod names;
mod new_buildings;
pub mod reading;
pub mod rotation;
pub mod timers;
pub mod upgrades;
pub mod walls;
pub mod window;

pub use battle::Bar;
pub use new_buildings::{find_pair, Pair};
