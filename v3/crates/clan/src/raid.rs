//! One raid attack in the Clan Capital: find a district that can be attacked, play every card, wait for the end.
use crate::{around, keep_picture, share, shore};
use core3::{ocr, say, Area, Bot, Config, Frame, Pt, Res};
use imgproc::{box_mean, canny, fill_ellipse, hsv, scale, Interp, Map};

const DISTRICT_MAP: Area = (180, 130, 1420, 880);
const PANEL: Area = (360, 640, 1450, 885);
const QUESTION_TITLE: Area = (500, 80, 1100, 180);
const QUESTION: Area = (950, 360, 1530, 650);
const BESIDE_PANEL: Pt = (1590, 400);
/// Where the districts usually are, the cheap ones first; for when their labels can't be read.
const DISTRICTS: [Pt; 7] = [(905, 840), (580, 830), (1130, 790), (770, 650), (975, 565), (410, 870), (760, 380)];

const CARD_Y: i32 = 815;
const CARDS: usize = 11;
const ROUNDS: usize = 4;
/// Spells of one card put on buildings before it is played like a troop.
const MOST_AIMED: usize = 6;
/// A count that went down changes more pixels than this, a refused tap none.
const CARD_CHANGED: usize = 60;
const STEP: Pt = (200, 90);
const BATTLE_SECONDS: f64 = 240.0;

fn card_x(i: usize) -> i32 {
    178 + (126.4 * i as f64).round_ties_even() as i32
}

// ---- before the battle ----

/// Labels like "35%" on the raid map as places to tap, the lowest first. 100 % is destroyed; a number that may be a
/// 100 % cut short ("00%") does not count.
fn district_labels(words: &[ocr::Word]) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for (i, w) in words.iter().enumerate() {
        let sign = words.get(i + 1).filter(|n| n.line == w.line && n.text == "%" && !w.text.ends_with('%'));
        let Some(number) = w.text.strip_suffix('%').map(str::trim_end).or(sign.map(|_| w.text.as_str())) else { continue };
        let digits = (1..=3).contains(&number.len()) && number.bytes().all(|c| c.is_ascii_digit());
        if !digits || w.conf < 70.0 || sign.is_some_and(|s| s.conf < 70.0) || (number.len() > 1 && number.starts_with('0')) {
            continue;
        }
        if number.parse::<i32>().is_ok_and(|n| n >= 100) {
            continue;
        }
        let parts = || std::iter::once(w).chain(sign);
        let left = parts().map(|p| p.x).min().unwrap_or(w.x);
        let right = parts().map(|p| p.x + p.w).max().unwrap_or(w.x);
        let bottom = parts().map(|p| p.y + p.h).max().unwrap_or(w.y);
        // the building is below its label
        let at = ((left + right) / 2, 875.min(bottom + 30));
        if !out.iter().any(|o| same_place(*o, at)) {
            out.push(at);
        }
    }
    out.sort_by_key(|p| -p.1);
    out
}

/// The districts on the raid map that still stand, as far as their labels can be read.
pub fn districts(f: &Frame) -> Vec<Pt> {
    district_labels(&words(f, DISTRICT_MAP))
}

fn same_place(a: Pt, b: Pt) -> bool {
    (a.0 - b.0).abs() < 55 && (a.1 - b.1).abs() < 55
}

/// Words in an area with their places on the screen, read at twice the size.
fn words(f: &Frame, a: Area) -> Vec<ocr::Word> {
    ocr::data(&scale(&f.crop(a), 2.0, 2.0, Interp::Cubic), 11).into_iter().filter(|w| w.conf >= 35.0)
        .map(|w| ocr::Word { x: a.0 + w.x / 2, y: a.1 + w.y / 2, w: (w.w / 2).max(1), h: (w.h / 2).max(1), ..w }).collect()
}

/// The colour of a button that can be pressed: red on the district panel, green in the "Attack Now?" window.
fn enabled(green: bool) -> impl Fn(u8, u8, u8) -> bool {
    move |h, s, v| (if green { (30..=100).contains(&h) } else { h < 12 || h > 170 }) && s > 90 && v > 90
}

fn is_enabled(f: &Frame, a: Area, green: bool) -> bool {
    share(f, a, enabled(green)) > 0.25
}

/// An Attack button that can be pressed, known by its lettering and its colour together. Grey buttons and coloured
/// panels don't count. `question`: the green one in the "Attack Now?" window. `read`: also read the text when no picture fits.
pub fn attack_button(b: &Bot, f: &Frame, question: bool, read: bool) -> Option<Pt> {
    let (area, key) = if question { (QUESTION, "capital_attack_confirm") } else { (PANEL, "capital_attack_grey") };
    if let Some(t) = b.vision.get(key) {
        for s in [1.0, 0.8, 1.2] {
            let img = scale(&t.img, s, s, Interp::Linear);
            let (w, h) = (img.w as i32, img.h as i32);
            let mut m = f.scores(&img, area);
            for _ in 0..5 {
                if m.d.is_empty() {
                    break;
                }
                let top = m.min_max();
                if top.max < 0.65 {
                    break;
                }
                let (x, y) = (area.0 + top.max_at.0, area.1 + top.max_at.1);
                if is_enabled(f, (x, y, x + w, y + h), question) {
                    return Some((x + w / 2, y + h / 2));
                }
                let (cx, cy) = top.max_at;
                m.blank((cx - w / 2, cy - h / 2), (cx + w / 2, cy + h / 2), -1.0);
            }
        }
    }
    // reading takes long: only when there is enough of the colour for a button at all
    let size = ((area.2 - area.0) * (area.3 - area.1)) as f64;
    if !read || share(f, area, enabled(question)) * size < 900.0 {
        return None;
    }
    let all = words(f, area);
    all.iter().filter(|w| {
        // "Attack Log" is something else
        w.text.eq_ignore_ascii_case("attack") && w.conf >= 75.0 && all.iter().filter(|o| o.line == w.line).count() == 1
    }).find(|w| {
        let left = area.0.max(w.x - 20);
        let top = area.1.max(w.y - 15);
        is_enabled(f, (left, top, left + w.w + 40, top + w.h + 30), question)
    }).map(|w| (w.x + w.w / 2, w.y + w.h / 2))
}

/// Open a district that can be attacked and press Attack. The labels on the map are tried before the usual places.
pub fn choose_district(b: &Bot) -> Res<bool> {
    let mut places = districts(&b.grab()?);
    if !places.is_empty() {
        say!("[CAPITAL] Found {} visible district label(s) below 100%", places.len());
    }
    for d in DISTRICTS {
        if !places.iter().any(|p| same_place(*p, d)) {
            places.push(d);
        }
    }
    for at in places {
        b.pause_point()?;
        b.tap(at)?;
        b.wait(1.2)?;
        for look in 0..3 {
            if let Some(attack) = attack_button(b, &b.grab()?, false, look == 2) {
                say!("[CAPITAL] Enabled district Attack button found at {attack:?}");
                b.tap(attack)?;
                return Ok(true);
            }
            b.wait(0.4)?;
        }
        b.tap(BESIDE_PANEL)?;
        b.wait(0.6)?;
    }
    Ok(false)
}

/// "Attack Now?": only its recognised green button is pressed, never a place where it should be.
fn confirm(b: &Bot) -> Res<bool> {
    if in_battle(&b.grab()?) {
        return Ok(true);
    }
    if b.wait_for("capital_attack_now", 0.8, QUESTION_TITLE, 6.0, 0.5)?.is_none() {
        say!("[CAPITAL] Attack confirmation did not open");
        return Ok(false);
    }
    for look in 0..3 {
        if let Some(at) = attack_button(b, &b.grab()?, true, look == 2) {
            say!("[CAPITAL] Attack Now? window: starting the raid attack");
            b.tap(at)?;
            b.wait(1.0)?;
            return Ok(true);
        }
        b.wait(0.5)?;
    }
    say!("[CAPITAL] Enabled confirmation button not recognised");
    Ok(false)
}

// ---- the battle ----

/// The red Surrender or End Battle button fills two thirds of this spot; no other screen has red there.
pub fn in_battle(f: &Frame) -> bool {
    share(f, (35, 645, 195, 695), |h, s, v| (h < 8 || h > 172) && s > 150 && v > 140) > 0.4
}

/// Cards with something left are bright, used ones grey, and through an empty place the dimmed map shows.
pub fn live_cards(f: &Frame) -> Vec<usize> {
    if !in_battle(f) {
        return vec![];
    }
    let bar = hsv(&f.crop((0, 770, 1600, 860))).channel(2);
    (0..CARDS).filter(|i| bar.crop((card_x(*i) - 40, 0, card_x(*i) + 40, 90)).mean() > 110.0).collect()
}

/// Buildings on the raid map with how much they stand out: compact, rich in contrast, not grass, water or long walls.
pub fn buildings(f: &Frame) -> Vec<(Pt, f32)> {
    if (f.w, f.h) != (1600, 900) {
        return vec![];
    }
    // without the buttons, the cards and the woods at the edge
    let (left, top) = (215, 110);
    let part = f.crop((left, top, 1385, 665));
    let colours = hsv(&part);
    let density = |v: Vec<f32>| box_mean(&Map { w: part.w, h: part.h, d: v }, 69, 53);
    let of = |fits: &dyn Fn(u8, u8, u8) -> bool| density(colours.d.chunks_exact(3).map(|p| fits(p[0], p[1], p[2]) as u8 as f32).collect());
    let detail = density(canny(&imgproc::gray(&part), 60, 145).d.iter().map(|&e| (e > 0) as u8 as f32).collect());
    let shade = of(&|_, _, v| v < 97);
    let trim = of(&|h, s, v| v > 175 && (s < 84 || (h < 25 && s > 135)));
    let green = of(&|h, s, _| (33..=115).contains(&h) && s > 85);
    let mut score = Map::new(part.w, part.h);
    for y in 28..part.h - 28 {
        for x in 35..part.w - 35 {
            let i = y * part.w + x;
            let (d, s, t, g) = (detail.d[i], shade.d[i], trim.d[i], green.d[i]);
            if d >= 0.105 && t >= 0.047 && s >= 0.10 && g <= 0.55 {
                score.d[i] = d + t.min(0.22) + s.min(0.2) - g * 0.26;
            }
        }
    }
    let mut out = vec![];
    for _ in 0..32 {
        let m = score.min_max();
        if m.max < 0.42 {
            break;
        }
        let at = (m.max_at.0 + left, m.max_at.1 + top);
        // the woods and cliffs around the district are as busy as buildings, but dark green all around
        if share(f, around(at, 110, 80), |h, s, v| (30..=90).contains(&h) && s > 70 && v < 120) <= 0.11 {
            out.push((at, m.max));
        }
        fill_ellipse(&mut score, m.max_at, 85, 64, -1.0);
    }
    out
}

fn distance(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0) as f64).hypot((a.1 - b.1) as f64 * 1.4)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spell {
    /// covers a group of buildings
    Frost,
    /// goes on one strong building
    Graveyard,
}

/// The best building for a spell, away from those that had one.
pub fn target(all: &[(Pt, f32)], spell: Spell, used: &[Pt]) -> Option<Pt> {
    let free: Vec<_> = all.iter().filter(|p| used.iter().all(|u| distance(p.0, *u) > 120.0)).collect();
    let worth = |p: &(Pt, f32)| match spell {
        Spell::Graveyard => p.1,
        Spell::Frost => free.iter().filter(|q| distance(p.0, q.0) <= 142.0).map(|q| q.1).sum(),
    };
    let mut best: Option<(f32, f32, Pt)> = None;
    for p in &free {
        let w = worth(p);
        if best.is_none_or(|b| (w, p.1) > (b.0, b.1)) {
            best = Some((w, p.1, p.0));
        }
    }
    best.map(|b| b.2)
}

/// Cards whose spell the player set by hand.
fn known_spells(c: &Config) -> Vec<(usize, Spell)> {
    let mut out: Vec<(usize, Spell)> = vec![];
    for (key, spell) in [("CAPITAL_FROST_SLOT", Spell::Frost), ("CAPITAL_GRAVEYARD_SLOT", Spell::Graveyard)] {
        match usize::try_from(c.int(key) - 1) {
            Ok(i) if i < CARDS && !out.iter().any(|o| o.0 == i) => out.push((i, spell)),
            _ => {}
        }
    }
    out
}

/// Spots from the middle of the map outwards, clear of End Battle, the cards and the speed button.
fn spots(shifted: bool) -> Vec<Pt> {
    let mut v: Vec<Pt> = (0..5).flat_map(|i| (0..5).map(move |j| (430 + i * STEP.0, 240 + j * STEP.1))).collect();
    v.sort_by(|a, b| {
        let far = |p: &Pt| ((p.0 - 830) as f64).powi(2) + ((p.1 - 420) as f64 * 1.6).powi(2);
        far(a).total_cmp(&far(b))
    });
    if shifted {
        v.iter_mut().for_each(|p| *p = (p.0 + STEP.0 / 2, p.1 + STEP.1 / 2));
    }
    v
}

fn pick_card(b: &Bot, i: usize) -> Res<Frame> {
    b.tap((card_x(i), CARD_Y))?;
    b.wait(0.3)?;
    b.grab()
}

/// Try a card on buildings. The game takes a spell there and refuses troops, so the card tells which of the two it is:
/// its count goes down or not. Every card has the whole district for itself, and starts again when each group of
/// buildings had one. Returns how often it was used.
fn aim(b: &Bot, i: usize, all: &[(Pt, f32)], used: &mut Vec<Pt>) -> Res<usize> {
    let picture = |f: &Frame| imgproc::gray(&f.crop((card_x(i) - 58, 735, card_x(i) + 58, 895)));
    for hits in 0..MOST_AIMED {
        let kind = if used.is_empty() { Spell::Frost } else { Spell::Graveyard };
        let Some(at) = target(all, kind, used).or_else(|| {
            used.clear();
            target(all, Spell::Frost, used)
        }) else { return Ok(hits) };
        let before = pick_card(b, i)?;
        if !live_cards(&before).contains(&i) {
            return Ok(hits);
        }
        b.tap_small(at)?;
        b.wait(0.5)?;
        let after = b.grab()?;
        let changed = picture(&before).absdiff(&picture(&after)).d.iter().filter(|v| **v > 40).count();
        if !in_battle(&after) || changed < CARD_CHANGED {
            return Ok(hits);
        }
        used.push(at);
        if !live_cards(&after).contains(&i) {
            return Ok(hits + 1);
        }
    }
    Ok(MOST_AIMED)
}

/// Play every card. Spells go on buildings, first those the player named, before troops cover the view; a spell that is
/// known, by the player or because buildings took it, does not go down the grid before the last round. Troops only land
/// in the area the game lights up, often a narrow strip, so every spot of a grid is tapped twice; the game ignores the
/// others. Returns how many cards still have something left.
pub fn deploy(b: &Bot) -> Res<usize> {
    let known = known_spells(&b.cfg());
    let mut used_by: Vec<Vec<Pt>> = vec![vec![]; known.len()];
    let (mut used, mut tried, mut spell) = (vec![vec![]; CARDS], [false; CARDS], [false; CARDS]);
    for round in 0..ROUNDS {
        let f = b.grab()?;
        let live = live_cards(&f);
        if live.is_empty() {
            return Ok(0);
        }
        let is_known = |i: &usize| known.iter().any(|k| k.0 == *i);
        let look = live.iter().any(|i| is_known(i) || spell[*i] || !tried[*i]);
        let mut all = if look { buildings(&f) } else { vec![] };
        if look && all.is_empty() && round == 0 {
            // the district may still be fading in
            b.wait(1.0)?;
            all = buildings(&b.grab()?);
        }
        for (n, (i, spell)) in known.iter().enumerate().filter(|(_, k)| live.contains(&k.0)) {
            let Some(at) = target(&all, *spell, &used_by[n]) else { continue };
            if live_cards(&pick_card(b, *i)?).contains(i) {
                b.tap_small(at)?;
                used_by[n].push(at);
                b.wait(0.3)?;
            }
        }
        let grid: Vec<Pt> = spots(round % 2 == 1).into_iter().flat_map(|p| [p, p]).collect();
        for i in live.into_iter().filter(|i| !is_known(i)) {
            if !all.is_empty() && (spell[i] || !std::mem::replace(&mut tried[i], true)) {
                let hits = aim(b, i, &all, &mut used[i])?;
                if hits > 0 {
                    spell[i] = true;
                    say!("[CAPITAL] Card {}: used on {hits} building(s)", i + 1);
                    if !live_cards(&b.grab()?).contains(&i) {
                        continue;
                    }
                }
            }
            if spell[i] && round + 1 < ROUNDS {
                continue;
            }
            b.tap((card_x(i), CARD_Y))?;
            b.wait(0.25)?;
            b.tap_many(&grid)?;
            b.wait(0.3)?;
        }
    }
    Ok(live_cards(&b.grab()?).len())
}

/// The raid attack after Attack was pressed on a district. True when the bot is back on the raid map.
pub fn battle(b: &Bot) -> Res<bool> {
    if !confirm(b)? {
        say!("[CAPITAL] Raid attack not started");
        keep_picture(b, "capital_confirmation_missing")?;
        return Ok(false);
    }
    if !shore::wait_screen(b, 20.0, |_, f| !live_cards(f).is_empty())? {
        say!("[CAPITAL] Raid battle / troop bar did not load");
        keep_picture(b, "capital_battle_not_started")?;
        return Ok(false);
    }
    b.wait(1.0)?;
    match deploy(b)? {
        0 => say!("[CAPITAL] Everything deployed"),
        n => say!("[CAPITAL] {n} card(s) could not be played completely"),
    }
    let start = b.now();
    let Some(map) = b.wait_for("capital_end_map", 0.8, (300, 330, 1300, 900), BATTLE_SECONDS, 2.0)? else {
        say!("[CAPITAL] Raid battle did not finish");
        keep_picture(b, "capital_battle_timeout")?;
        return Ok(false);
    };
    say!("[CAPITAL] Raid battle finished after {:.0} s", b.now() - start);
    b.tap(map)?;
    shore::wait_screen(b, 20.0, shore::on_raid_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: i32, y: i32, conf: f32, line: u32) -> ocr::Word {
        ocr::Word { text: text.into(), conf, x, y, w: 30, h: 12, line: (1, 1, line) }
    }

    #[test]
    fn only_districts_that_still_stand() {
        let w = [word("25%", 330, 430, 95.0, 1), word("100%", 430, 530, 95.0, 2), word("00%", 530, 630, 95.0, 3),
            word("0%", 630, 680, 95.0, 4), word("12%", 230, 180, 40.0, 5), word("150%", 430, 180, 95.0, 6), word("7", 900, 300, 95.0, 7)];
        assert_eq!(district_labels(&w), [(645, 722), (345, 472)]);
        assert_eq!(district_labels(&[word("35", 230, 180, 95.0, 1), word("%", 262, 180, 95.0, 1)]).len(), 1);
        assert_eq!(district_labels(&[word("35", 230, 180, 95.0, 1), word("%", 262, 180, 95.0, 2)]).len(), 0);
    }

    #[test]
    fn frost_likes_groups_and_graveyard_the_strongest() {
        let all = [((350, 400), 0.6), ((420, 400), 0.6), ((1020, 240), 0.8)];
        assert_eq!(target(&all, Spell::Graveyard, &[]), Some((1020, 240)));
        assert_eq!(target(&all, Spell::Frost, &[]), Some((350, 400)));
        assert_eq!(target(&all, Spell::Frost, &[(350, 400)]), Some((1020, 240)));
        assert_eq!(target(&[], Spell::Graveyard, &[]), None);
    }

    #[test]
    fn the_grid_starts_in_the_middle() {
        assert_eq!(spots(false)[0], (830, 420));
        assert_eq!(spots(true)[0], (930, 465));
        assert_eq!(spots(false).len(), 25);
        assert_eq!((card_x(0), card_x(10)), (178, 1442));
    }
}
