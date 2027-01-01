//! What every part of the bot stands on: the emulator, the settings, reading the screen, stopping and pausing.
pub mod actions;
pub mod bot;
pub mod brain;
pub mod config;
pub mod control;
pub mod device;
pub mod freeze;
pub mod gesture;
pub mod log;
pub mod memory;
pub mod ocr;
pub mod paths;
pub mod points;
pub mod process;
pub mod recovery;
pub mod site;
pub mod stats;
pub mod testing;
pub mod vision;
pub mod zoom;

pub use bot::Bot;
pub use brain::{Battle, Brain, Gate};
pub use config::Config;
pub use control::{lost, Control, Halt, Res};
pub use imgproc::{Img, Rect};
pub use stats::Stats;
pub use vision::{EndButton, Frame, Hit, Tpl, Vision};

pub type Pt = (i32, i32);
/// x1, y1, x2, y2
pub type Area = (i32, i32, i32, i32);

pub const PACKAGE: &str = "com.supercell.clashofclans";
