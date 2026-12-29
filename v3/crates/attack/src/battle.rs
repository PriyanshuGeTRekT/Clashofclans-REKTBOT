//! A whole battle: from the base on the screen, over the attack and the wait for its end, back to the village.
use crate::fight::Fight;
use crate::speed::Speed;
use crate::{air, csv, finish, lootmax, STRATEGIES};
use core3::{actions, freeze::Freeze, lost, say, Battle, Bot, Config, Frame, Pt, Res};
use std::rc::Rc;

const END_KEYS: [&str; 3] = ["return_home", "claim_reward", "card_claim"];
/// a battle lasts three minutes at most
const TIMEOUT: f64 = 240.0;

/// Attack the base on the screen and return home. `kind`: farm, ranked or war. `strategy`: one of `STRATEGIES`, or
/// lootmax. None when the battle was over without a result, for example because the user ended it.
pub fn battle(b: &Bot, kind: &str, strategy: &str, offered: [i64; 3]) -> Res<Option<Battle>> {
    let cfg = b.cfg();
    let start = b.now();
    let first = b.grab()?;
    let (name, at) = townhall(b, &first).map_or((None, None), |(n, p)| (Some(n), Some(p)));
    let mut f = Fight::new(b, first, at);
    let used = attack(&mut f, &cfg, kind, strategy)?;
    say!("[BATTLE] Attack finished, waiting for battle to end");
    let mut damage = None;
    let Some(last) = wait_for_end(&mut f, &cfg, kind, start, &mut damage)? else { return Ok(None) };
    let mut result = Battle { kind: kind.into(), strategy: used, offered, townhall: name, damage, seconds: b.now() - start, ..Default::default() };
    say!("[BATTLE] Battle ended");
    if kind == "farm" {
        farm_result(b, last, &mut result)?;
    } else {
        b.wait(1.5)?; // the stars come one by one
        let f = b.grab()?;
        result.stars = b.vision.battle_stars(&f);
        b.brain().battle_ended(b, &f, &result);
        actions::return_home(b)?;
        b.wait(5.0)?;
    }
    Ok(Some(result))
}

/// Its name (th17) and place. A look that no picture knows is kept, so that one can be cut from it.
fn townhall(b: &Bot, f: &Frame) -> Option<(String, Pt)> {
    if let Some((name, at, score)) = b.vision.townhall(f) {
        say!("[ATTACK] TH accepted: {name} ({score:.2})");
        return Some((name, at));
    }
    say!("[VISION] TH not recognised, aiming at the base centre");
    if b.due("th_unknown") {
        b.later("th_unknown", 600.0);
        b.save_picture(f, "th_unknown/th_unknown");
    }
    None
}

fn attack(f: &mut Fight, cfg: &Config, kind: &str, strategy: &str) -> Res<String> {
    let start = f.b.now();
    let strategy = if strategy == "lootmax" { "lootmax" } else {
        STRATEGIES.iter().find(|s| **s == strategy).copied().unwrap_or_else(|| {
            say!("[ATTACK] Strategy '{strategy}' is not known, using edragon");
            "edragon"
        })
    };
    say!("[ATTACK] {} attack with {strategy}", kind);
    let used = match strategy {
        "lootmax" => {
            lootmax::run(f)?;
            return Ok(strategy.into());
        }
        "dragon" | "edragon" => air::run(f, strategy)?,
        "csv" => {
            csv::run(f, &chosen_script(cfg, kind))?;
            strategy
        }
        _ => {
            csv::run(f, match strategy {
                "valkyrie" => "ACBot-Valkyrie Quake",
                "sminion" => "ACBot-SuperMinion Quake",
                "sbarb" => "ACBot-Super Barb",
                "barch" => "ACBot-BArch Goblin",
                _ => "PHMOD-Thrower Smash",
            })?;
            strategy
        }
    };
    // every card left in the bar is used for what it is good for
    f.started((f.b.now() - start - 4.0).max(0.0));
    f.play_bar("left over or beyond the end of the bar")?;
    Ok(used.into())
}

fn chosen_script(cfg: &Config, kind: &str) -> String {
    let own = match kind {
        "war" => cfg.text("WAR_CSV_SCRIPT"),
        "ranked" if cfg.text("RANKED_ATTACK_STRATEGY") == "csv" => cfg.text("RANKED_CSV_SCRIPT"),
        _ => String::new(),
    };
    [own, cfg.text("CSV_ATTACK_SCRIPT")].into_iter().find(|s| !s.is_empty()).unwrap_or(csv::DEFAULT.into())
}

/// The end screen, or None when the village is there instead.
fn wait_for_end(f: &mut Fight, cfg: &Config, kind: &str, start: f64, damage: &mut Option<i64>) -> Res<Option<Rc<Frame>>> {
    let b = f.b;
    let (mut freeze, mut speed, mut watch, mut since) = (Freeze::default(), Speed::default(), finish::Watch::new(b.now()), b.now());
    loop {
        let before = b.now();
        b.pause_point()?;
        since += b.now() - before;
        f.touched();
        let shot = f.see()?;
        if b.vision.is_battle_end(&shot) {
            return Ok(Some(shot));
        }
        if freeze.frozen(shot.grey(), b.now()) {
            b.save_picture(&shot, "battle_frozen");
            return lost("the game was frozen during the battle");
        }
        // after a pause the user can have ended the battle himself
        if !b.vision.is_battle(&shot) && b.vision.is_home(&shot) {
            b.wait(0.7)?;
            if b.is_home()? {
                say!("[BATTLE] The village is on the screen, so the battle is over");
                return Ok(None);
            }
            continue;
        }
        *damage = finish::damage(&b.vision, &shot).filter(|_| finish::is_live(b, &shot)).or(*damage);
        if kind == "farm" && watch.check(f, cfg)? {
            continue;
        }
        if b.now() - since > TIMEOUT {
            b.save_picture(&shot, "battle_timeout");
            if b.vision.any(&shot, &END_KEYS, 0.85, shot.whole()) {
                say!("[BATTLE] End screen found outside the expected region");
                return Ok(Some(shot));
            }
            return lost("the battle did not end in time");
        }
        if f.claim_reward()? {
            f.play_bar("from the reward")?; // it can be troops
        } else if f.spells.is_empty() || b.now() - start >= 120.0 {
            speed.check(f)?; // a spell that is never cast must not hold this up to the end
        }
        f.round()?;
        b.wait(1.5)?;
    }
}

/// Loot, stars and statistics, then what the end screen offers: a card, a chest or the way home.
fn farm_result(b: &Bot, first: Rc<Frame>, result: &mut Battle) -> Res<()> {
    let mut shot = first;
    result.won = b.vision.battle_loot(&shot);
    // the numbers appear one after another: read until two reads agree. Two empty ones prove nothing
    for _ in 0..5 {
        b.wait(0.6)?;
        shot = Rc::new(b.grab()?);
        let now = b.vision.battle_loot(&shot);
        let same = now == result.won && now != [0; 3];
        result.won = now;
        if same {
            break;
        }
    }
    result.stars = b.vision.battle_stars(&shot);
    let [gold, elixir, dark] = result.won;
    b.stat(|s| {
        s.attacks += 1;
        s.gold += gold;
        s.elixir += elixir;
        s.dark += dark;
        s.record_stars(result.stars);
        s.record_townhall(result.townhall.as_deref());
    });
    say!("[BATTLE] Result: {} star(s), loot {gold}/{elixir}/{dark} ({})", result.stars, result.strategy);
    b.brain().battle_ended(b, &shot, result);
    let shot = b.grab()?;
    if let Some(at) = b.vision.find(&shot, "card_claim", 0.85, None) {
        say!("[CARD] Card Detected");
        b.tap(at)?;
        b.wait(5.0)?;
        for _ in 0..5 {
            b.tap((832, 584))?;
            b.wait(0.1)?;
        }
        b.wait(4.0)?;
        b.tap((832, 784))?;
    } else if let Some(at) = b.vision.find(&shot, "claim_reward", 0.85, None) {
        say!("[TREASURE] Treasure Chest detected");
        b.tap(at)?;
        actions::open_chest(b)?;
    } else {
        actions::return_home(b)?;
    }
    b.wait(3.0)?;
    actions::close_star_bonus(b, 3.0)?;
    Ok(())
}
