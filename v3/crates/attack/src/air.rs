//! Dragon and Electro Dragon attacks: a line of air troops on the side nearest the Town Hall, then balloons, event troops,
//! heroes, the siege machine and the abilities. Spells follow the troops (spells.rs).
use crate::bar::{Bar, Card, Kind};
use crate::drops::midpoint;
use crate::fight::Fight;
use crate::geometry::{self as geo, EDGES, SIDES};
use core3::{say, Res};

/// housing space of the air troops that can be the main line
const SPACE: [(&str, i64); 6] = [
    ("troop_super_dragon", 40), ("troop_inferno_dragon", 15), ("troop_bdragon", 10), ("troop_super_minion", 12),
    ("troop_rocket_balloon", 8), ("troop_minion", 2),
];
const HERO_ORDER: [&str; 5] = ["hero_queen", "hero_king", "hero_warden", "hero_prince", "hero_rc"];
/// an event troop whose number can't be read
const EVENT_COUNT: i64 = 10;
const EVENT_WIDTH: f64 = 280.0;

/// The card the attack is built on. Without the wanted dragons that is the biggest air troop by housing space, or the
/// biggest card without a picture.
fn main_card(bar: &Bar, electric: bool) -> Option<Card> {
    let wanted = if electric { "troop_edragon" } else { "troop_dragon" };
    if let Some(c) = bar.find(wanted) {
        return Some(c.clone()).filter(|c| c.n() > 0);
    }
    if !electric {
        return None;
    }
    let new = bar.of(Kind::Troop).filter(|c| !c.known() && c.n() >= 3).max_by_key(|c| c.n());
    let known = SPACE.iter().filter_map(|(name, space)| bar.find(name).map(|c| (c.n() * space, c))).max_by_key(|x| x.0);
    let card = match (known, new) {
        (Some((size, c)), new) if size >= 40 && new.map_or(true, |n| size >= n.n() * 10) => c,
        (_, new) => new?,
    };
    say!("[EDRAGON] No Electro Dragons in the army: {}x {} go in as the main line", card.n(), card.title());
    Some(card.clone())
}

/// Heroes in a fixed order, unknown ones last. The Dragon Duke goes in apart from them.
fn heroes(bar: &Bar) -> (Vec<Card>, Vec<Card>) {
    let mut all: Vec<Card> = bar.of(Kind::Hero).cloned().collect();
    all.sort_by_key(|h| (HERO_ORDER.iter().position(|n| h.is(n)).unwrap_or(9), h.name.clone()));
    all.into_iter().partition(|h| !h.is("hero_duke"))
}

/// Returns the strategy that was really used: each hands an army of the other kind over.
pub fn run(f: &mut Fight, strategy: &'static str) -> Res<&'static str> {
    let mut bar = f.read()?;
    let has = |n: &str| bar.find(n).is_some();
    let electric = match (strategy == "edragon", has("troop_edragon"), has("troop_dragon")) {
        (true, false, true) => {
            say!("[EDRAGON] No Electro Dragons in the army but Dragons are: using the Dragon strategy");
            false
        }
        (false, true, false) => {
            say!("[DRAGON] No Dragons in the army but Electro Dragons are: using the Electro Dragon strategy");
            true
        }
        (e, ..) => e,
    };
    let used = if electric { "edragon" } else { "dragon" };
    log_bar(used, &bar);
    let cfg = f.b.cfg();
    let usual: f64 = if electric { 320.0 } else { 360.0 };
    let width = if cfg.on("AIR_TROOP_WIDTH_ENABLED") { cfg.int("AIR_TROOP_WIDTH").clamp(50, 500) as f64 } else { usual };
    let th = f.front.townhall;
    let entry = f.b.brain().entry_point(f.b, &f.first, th);
    let side = SIDES[geo::nearest_side(entry, &SIDES)];
    let centre = geo::nearest(th, side, width / 2.0);
    (f.front.side, f.front.centre) = (side, centre);
    let Some(main) = main_card(&bar, electric) else {
        f.open_with_what_is_there(used)?;
        return Ok(used);
    };

    f.drop(main.at(), &geo::row(side, centre, width, main.n() as usize))?;
    f.started(0.0);
    f.plan_known(&bar);
    f.b.wait(0.3)?;
    // riders and balloons fly with the main line, not after the heroes
    let mut line = vec![main];
    for c in ["troop_dragon_rider", "troop_balloon"].iter().filter_map(|n| bar.find(n)).filter(|c| c.n() > 0) {
        f.drop(c.at(), &geo::row(side, centre, width, c.n() as usize))?;
        line.push(c.clone());
    }
    f.drop_missing(&line, side, centre, width)?;
    f.pause(0.4)?;
    event_troops(f, side)?;
    f.pause(0.25)?;

    let (heroes, duke) = heroes(&bar);
    let point = geo::nearest(th, side, 0.0);
    for h in &heroes {
        f.drop_hero(h, point)?;
    }
    for h in &duke {
        let next = (geo::nearest_side(th, &EDGES) + if fastrand::bool() { 1 } else { 3 }) % 4;
        f.drop_hero(h, midpoint(EDGES[next]))?;
    }
    f.cast_due(Some(1))?;
    f.reward_between(&mut bar)?;
    if let Some(s) = bar.siege().cloned() {
        // three places here, so the rest is not held up; the look at the whole bar tries all of them
        f.place_siege(&s, point, 3)?;
    }
    f.reward_between(&mut bar)?;
    f.pause(f.ability_delay(0.5))?;
    f.reward_between(&mut bar)?;
    let now = |bar: &Bar, list: &[Card]| list.iter().filter_map(|h| bar.find(&h.name).cloned()).collect::<Vec<_>>();
    f.use_heroes(&now(&bar, &heroes))?;
    left_over(f)?;
    f.reward_between(&mut bar)?;
    f.use_heroes(&now(&bar, &duke))?;
    Ok(used)
}

/// Event troops, and troops without a picture (new ones), right behind the main line.
fn event_troops(f: &mut Fight, side: geo::Side) -> Res<()> {
    if !f.ready()? {
        return Ok(());
    }
    let bar = f.read()?;
    let frame = f.see()?;
    let look = crate::bar::Look::new(&frame);
    for c in bar.of(Kind::Troop).filter(|c| c.name.starts_with("event_") || !c.known()) {
        let n = match c.n() {
            0 if look.is_grey(c.at()) => continue,
            0 => EVENT_COUNT,
            n => n.min(40),
        };
        say!("[EVENT] {n}x {} with the army", c.title());
        f.drop(c.at(), &geo::free_row(side, midpoint(side), EVENT_WIDTH, n as usize))?;
        f.b.wait(0.15)?;
    }
    Ok(())
}

fn left_over(f: &mut Fight) -> Res<()> {
    let cards: Vec<_> = f.read()?.of(Kind::Troop).filter(|c| c.known() && c.n() > 0).map(|c| (c.clone(), c.n())).collect();
    if !cards.is_empty() {
        f.drop_troops(cards, "left over", 0)?;
    }
    Ok(())
}

pub fn log_bar(tag: &str, bar: &Bar) {
    let list = |k: Kind, count: bool| {
        let l: Vec<String> = bar.of(k).map(|c| if count { format!("{}={}", c.title(), c.n()) } else { c.title() }).collect();
        if l.is_empty() { "-".into() } else { l.join(", ") }
    };
    say!("[{}] HEROES: {}; SIEGE: {}; TROOPS: {}; SPELLS: {}", tag.to_uppercase(), list(Kind::Hero, false), list(Kind::Siege, false), list(Kind::Troop, true), list(Kind::Spell, true));
}
