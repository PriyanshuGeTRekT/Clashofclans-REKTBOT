//! Damage and stars while a battle runs, and ending it early: on stars, on damage, or when nothing changes any more.
use crate::fight::Fight;
use core3::{say, vision::WHITE, Area, Bot, Config, Frame, Res};

const DAMAGE: Area = (1400, 648, 1590, 702);
const STARS: Area = (1180, 630, 1460, 710);
const BUTTON: Area = (0, 600, 260, 740);
const CONFIRM: Area = (500, 450, 1200, 800);

/// The battle runs: its red button reads "Surrender" before the first star and "End Battle" after it.
pub fn is_live(b: &Bot, f: &Frame) -> bool {
    b.vision.any(f, &["battle_end_button", "battle_surrender_button"], 0.8, BUTTON)
}

/// Overall damage in percent.
pub fn damage(b: &core3::Vision, f: &Frame) -> Option<i64> {
    let (mask, mut boxes) = b.glyphs(&f.crop(DAMAGE), WHITE);
    boxes.retain(|b| b.h > 20);
    b.number(&mask, &boxes).filter(|n| (0..=100).contains(n))
}

pub fn stars(v: &core3::Vision, f: &Frame) -> usize {
    let Some(t) = v.get("battle_star_earned") else { return 0 };
    f.all(&t.img, STARS, 0.8, t.img.w as i32, t.img.h as i32).len().min(3)
}

/// End the battle. The Okay belongs to the question that this tap opened.
/// False when that question was not recognised.
pub fn end(f: &mut Fight, why: &str) -> Res<bool> {
    say!("[END BATTLE] Ending battle: {why}");
    f.tap((115, 668))?;
    f.b.wait(1.5)?;
    let shot = f.see()?;
    let okay = f.b.vision.find(&shot, "battle_end_okay", 0.8, CONFIRM);
    match okay {
        Some(at) => f.tap(at)?,
        None => {
            say!("[END BATTLE] Confirm button not recognised");
            f.b.save_picture(&shot, "end_battle_dialog");
        }
    }
    f.b.wait(1.0)?;
    Ok(okay.is_some())
}

/// Watches a farm battle for a wanted end.
pub struct Watch {
    last: f64,
    changed: f64,
    damage: Option<i64>,
    loot: [i64; 3],
    /// so often the game did not ask whether to end it
    refused: u32,
}

impl Watch {
    pub fn new(now: f64) -> Watch {
        Watch { last: 0.0, changed: now, damage: None, loot: [0; 3], refused: 0 }
    }

    fn ended(&mut self, done: bool) {
        if !done {
            self.refused += 1;
            if self.refused == 3 {
                say!("[END BATTLE] The battle can't be ended early, playing it to its end");
            }
        }
    }

    /// True when it ended the battle.
    pub fn check(&mut self, f: &mut Fight, c: &Config) -> Res<bool> {
        let now = f.b.now();
        if !c.on("END_BATTLE_ENABLED") || now - self.last < 2.0 || self.refused >= 3 {
            return Ok(false);
        }
        self.last = now;
        let shot = f.see()?;
        if !is_live(f.b, &shot) {
            return Ok(false);
        }
        let (damage, stars) = (damage(&f.b.vision, &shot), stars(&f.b.vision, &shot));
        let (want_stars, want_damage, idle) = (c.int("END_BATTLE_STARS"), c.int("END_BATTLE_DAMAGE"), c.num("END_BATTLE_NO_CHANGE_SECONDS"));
        let shown = damage.map_or("?".into(), |d| d.to_string());
        if want_stars > 0 && stars as i64 >= want_stars {
            self.ended(end(f, &format!("{stars} star(s) reached"))?);
            return Ok(true);
        }
        if want_damage > 0 && damage.is_some_and(|d| d >= want_damage) {
            self.ended(end(f, &format!("{shown}% damage reached"))?);
            return Ok(true);
        }
        if idle > 0.0 {
            let loot = f.b.vision.enemy_loot(&shot);
            if damage != self.damage || (loot != [0; 3] && loot != self.loot) {
                self.changed = now;
            }
            self.damage = damage;
            if loot != [0; 3] {
                self.loot = loot;
            }
            if now - self.changed >= idle {
                self.ended(end(f, &format!("no damage or loot change for {idle:.0} s ({shown}%, {stars} star(s))"))?);
                return Ok(true);
            }
        }
        Ok(false)
    }
}
