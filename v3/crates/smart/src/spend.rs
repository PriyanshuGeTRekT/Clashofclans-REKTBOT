//! Loot that does not fit into a full storage is lost, so a full resource does not count when a base is judged.
use crate::commas;
use core3::{say, Bot, Frame};

const FULL: f64 = 0.985;
const MOST_SKIPS: u32 = 25;
pub const NAMES: [&str; 3] = ["gold", "elixir", "dark"];

#[derive(Default)]
struct Storages {
    full: [bool; 3],
    skips: u32,
}

/// Look at the storage bars in the home village and remember which are full.
pub fn read_home(b: &Bot, f: &Frame) -> [bool; 3] {
    let full = b.vision.storage_fill(f).map(|v| v >= FULL);
    if b.kept_own::<Storages, _>(|s| std::mem::replace(&mut s.full, full)) != full {
        let names: Vec<&str> = NAMES.iter().zip(full).filter(|(_, f)| *f).map(|(n, _)| *n).collect();
        say!("[SMART] Storages full: {}", if names.is_empty() { "none".into() } else { names.join(", ") });
    }
    full
}

/// Gold, elixir, dark elixir, as last seen at home.
pub fn full(b: &Bot) -> [bool; 3] {
    b.kept_own::<Storages, _>(|s| s.full)
}

pub fn skip(b: &Bot, [gold, elixir, dark]: [i64; 3]) -> bool {
    let c = b.cfg();
    let (other, least_dark) = (c.int("SMART_FULL_MIN_OTHER"), c.int("SMART_FULL_MIN_DARK"));
    let full = full(b);
    let dark_ok = !full[2] && dark >= least_dark;
    let (ok, why) = match full {
        [false, false, _] => (true, String::new()),
        // nothing can be kept: no attack at all, however many bases that skips (the home check rests the game)
        [true, true, true] => {
            say!("[SMART] Every storage is full: skipping, nothing more can be kept");
            return true;
        }
        [true, true, false] => (dark_ok, format!("gold and elixir are full, dark {} < {}", commas(dark), commas(least_dark))),
        [true, false, _] => (elixir >= other || dark_ok, format!("gold is full, elixir {} < {}", commas(elixir), commas(other))),
        [false, true, _] => (gold >= other || dark_ok, format!("elixir is full, gold {} < {}", commas(gold), commas(other))),
    };
    let many = b.kept_own::<Storages, _>(|s| {
        let many = !ok && s.skips >= MOST_SKIPS;
        s.skips = if ok || many { 0 } else { s.skips + 1 };
        many
    });
    if many {
        say!("[SMART] Many bases skipped in a row, attacking this one anyway");
    } else if !ok {
        say!("[SMART] Skipping base: {why}");
    }
    !ok && !many
}
