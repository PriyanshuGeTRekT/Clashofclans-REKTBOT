//! Active hours, breaks and the wanted end. Outside the hours and during a break the game is closed, like a player who
//! puts the phone away.
use crate::{commas, local};
use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};
use core3::{say, Bot, Config, Gate, Res, Stats};

#[derive(Default)]
struct Breaks {
    next: Option<f64>,
}

/// Is this hour of the day one to play in? The hours may go over midnight; the same hour twice means always.
pub fn active_hour(c: &Config, hour: i64) -> bool {
    let (start, end) = (c.int("SCHED_START_HOUR").rem_euclid(24), c.int("SCHED_END_HOUR").rem_euclid(24));
    !c.on("SCHED_ACTIVE_HOURS_ENABLED") || start == end
        || if start < end { (start..end).contains(&hour) } else { hour >= start || hour < end }
}

fn seconds_until(now: NaiveDateTime, hour: i64) -> f64 {
    let mut start = now.date().and_time(NaiveTime::from_hms_opt(hour.rem_euclid(24) as u32, 0, 0).unwrap_or_default());
    if start <= now {
        start += Duration::days(1);
    }
    (start - now).num_milliseconds() as f64 / 1000.0
}

/// Why the bot has done what it was asked to do, None when it goes on.
pub fn wanted_end(c: &Config, s: &Stats, now: f64) -> Option<String> {
    if !c.on("END_CONDITIONS_ENABLED") {
        return None;
    }
    let (attacks, hours) = (c.int("END_AFTER_ATTACKS"), c.num("END_AFTER_HOURS"));
    if attacks > 0 && s.attacks as i64 >= attacks {
        return Some(format!("{attacks} attacks done"));
    }
    if hours > 0.0 && now - s.started >= hours * 3600.0 {
        return Some(format!("{hours} hours played"));
    }
    [("END_AFTER_GOLD", s.gold, "gold"), ("END_AFTER_ELIXIR", s.elixir, "elixir"), ("END_AFTER_DARK", s.dark, "dark elixir")].into_iter()
        .find(|(key, have, _)| (1..=*have).contains(&c.int(key)))
        .map(|(key, _, name)| format!("{} {name} gained", commas(c.int(key))))
}

/// Minutes between two settings, whichever is the larger one, in seconds.
fn between(c: &Config, a: &str, b: &str) -> f64 {
    let (a, b) = (c.num(a).max(1.0), c.num(b).max(1.0));
    60.0 * (a.min(b) + (a - b).abs() * fastrand::f64())
}

/// Close the game and wait. Stop and "Run recovery" end the wait; the game has to be started again afterwards.
pub fn idle(b: &Bot, seconds: f64, why: &str) -> Res<()> {
    b.rest(seconds, why)
}

/// Time to go home from the Builder Base: the hours are over, or the bot has done what it should.
pub fn leave(b: &Bot) -> bool {
    let (c, now) = (b.cfg(), b.now());
    !active_hour(&c, local(now).hour() as i64) || b.stat(|s| wanted_end(&c, s, now)).is_some()
}

/// Ask in the home village before anything is started. `Relaunch`: the game was closed for a while.
pub fn gate(b: &Bot) -> Res<Option<Gate>> {
    let (c, now) = (b.cfg(), b.now());
    if let Some(why) = b.stat(|s| wanted_end(&c, s, now)) {
        say!("[SCHEDULE] End condition reached: {why}");
        return Ok(Some(Gate::End(why)));
    }
    let clock = local(now);
    if !active_hour(&c, clock.hour() as i64) {
        idle(b, seconds_until(clock.naive_local(), c.int("SCHED_START_HOUR")), "Outside active hours")?;
        return Ok(Some(Gate::Relaunch));
    }
    if !c.on("SCHED_BREAKS_ENABLED") {
        b.kept::<Breaks, _>(|k| k.next = None);
        return Ok(None);
    }
    let play = between(&c, "SCHED_BREAK_EVERY_MIN", "SCHED_BREAK_EVERY_MAX");
    let length = between(&c, "SCHED_BREAK_LENGTH_MIN", "SCHED_BREAK_LENGTH_MAX");
    let rest = b.kept::<Breaks, _>(|k| {
        let due = k.next.is_some_and(|t| now >= t);
        if due || k.next.is_none() {
            k.next = Some(now + play + if due { length } else { 0.0 });
        }
        due
    });
    if rest {
        idle(b, length, "Taking a break")?;
        return Ok(Some(Gate::Relaunch));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_next_start() {
        let at = |h, m| chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(h, m, 0).unwrap();
        assert_eq!(seconds_until(at(7, 30), 8), 1800.0);
        assert_eq!(seconds_until(at(23, 0), 8), 9.0 * 3600.0);
        assert_eq!(seconds_until(at(8, 0), 8), 86400.0);
    }
}
