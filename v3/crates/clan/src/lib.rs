//! Everything with the clan: Clan Games, the Clan Capital (raids and treasury), the Forge.
mod army;
pub use army::row_card;
pub mod capital;
pub mod challenges;
pub mod forge;
pub mod games;
pub mod raid;
pub mod shore;
pub mod tiles;

use core3::{Area, Bot, Config, Frame, Pt, Res};
use imgproc::{hsv, Img};

/// Share of the pixels in an area whose hue (0 to 180), saturation and brightness fit.
pub(crate) fn share(f: &Img, area: Area, fits: impl Fn(u8, u8, u8) -> bool) -> f64 {
    let c = hsv(&f.crop(area));
    if c.is_empty() {
        return 0.0;
    }
    c.d.chunks_exact(3).filter(|p| fits(p[0], p[1], p[2])).count() as f64 / (c.w * c.h) as f64
}

/// Mean of the hue (0), saturation (1) or brightness (2) in an area, 0 outside the screen.
pub(crate) fn mean(f: &Img, area: Area, channel: usize) -> f64 {
    let c = hsv(&f.crop(area));
    if c.is_empty() { 0.0 } else { c.channel(channel).mean() }
}

pub(crate) fn around(p: Pt, dx: i32, dy: i32) -> Area {
    (p.0 - dx, p.1 - dy, p.0 + dx, p.1 + dy)
}

pub(crate) fn middle(a: Area) -> Pt {
    ((a.0 + a.2) / 2, (a.1 + a.3) / 2)
}

/// Modes in which the bot does nothing but attack, or nothing but play for Clan Games.
pub(crate) fn no_extras(c: &Config) -> bool {
    c.on("HOME_ATTACK_ONLY") || (c.on("CLAN_GAMES") && c.on("CG_ONLY"))
}

/// Keep a picture of a screen that was not what the bot expected.
pub(crate) fn keep_picture(b: &Bot, name: &str) -> Res<Frame> {
    let f = b.grab()?;
    b.save_picture(&f, name);
    Ok(f)
}
