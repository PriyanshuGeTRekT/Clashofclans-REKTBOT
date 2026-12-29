//! Attack scripts in the MyBot format: lines `COMMAND |v1 |v2 |...`, and where their drop lines lie on this screen.
//!
//! MAKE draws a line of places (A to Z) along half a side of the village, DROP puts a card on places of such lines, WAIT
//! waits, RECALC reads the bar again. SIDE says from where to attack; only a forced side and the Town Hall count here.
//! Army and window settings (TRAIN, REDLN, CCREQ, ...) are left out.
use crate::geometry::{self as geo, DIAMOND_MIDDLE, EDGES, P};
use crate::redline::RedLine;
use core3::{say, Pt};
use std::collections::HashMap;

/// The scripts count in tiles of 8 px on a smaller screen; the village is drawn 1.53 times as large here.
const TILE: i32 = 12;
const SCALE: f64 = 1.53;

/// A random whole number from the first to the second, both included. Tests put in a fixed one.
pub type Dice<'a> = &'a mut dyn FnMut(i64, i64) -> i64;

pub fn dice(a: i64, b: i64) -> i64 {
    fastrand::i64(a.min(b)..=a.max(b))
}

/// "5" or "12000-15000"
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Span(pub i64, pub i64);

impl Span {
    pub fn pick(self, dice: Dice) -> i64 {
        if self.0 == self.1 { self.0 } else { dice(self.0, self.1) }
    }

    fn read(v: &str, empty: i64) -> Option<Span> {
        if v.is_empty() {
            return Some(Span(empty, empty));
        }
        // a minus at the start is a sign
        let cut = v.char_indices().skip(1).find(|c| c.1 == '-').map(|c| c.0);
        let (a, b) = match cut {
            Some(i) => (v[..i].trim().parse::<i64>().ok()?, v[i + 1..].trim().parse::<i64>().ok()?),
            None => (v.parse().ok()?, v.parse().ok()?),
        };
        Some(Span(a.min(b), a.max(b)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Make {
    pub name: String,
    pub side: String,
    pub points: i64,
    pub tiles: i64,
    /// from the corner to the middle of the side
    pub inwards: bool,
    pub random: (i64, i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    pub lines: Vec<String>,
    /// places on the lines, counted from 1
    pub places: Vec<i64>,
    pub count: Span,
    pub troop: String,
    /// milliseconds after a tap, between two places, and at the end
    pub tap_wait: Span,
    pub place_wait: Span,
    pub after: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Make(Make),
    Drop(Drop),
    Wait(Span),
    Recalc,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub forced_side: String,
    /// attack from the Town Hall's side
    pub by_townhall: bool,
    pub lines: Vec<Line>,
}

/// "5", "1-5", "6-1", "9,7,5"
fn places(v: &str) -> Option<Vec<i64>> {
    if v.contains(',') {
        return v.split(',').map(str::trim).filter(|x| !x.is_empty()).map(|x| x.parse().ok()).collect();
    }
    match v.split_once('-') {
        Some((a, b)) => {
            let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            Some(if a <= b { (a..=b).collect() } else { (b..=a).rev().collect() })
        }
        None => Some(vec![v.parse().ok()?]),
    }
}

fn line(command: &str, v: &[&str]) -> Option<Line> {
    Some(match command {
        "MAKE" => Line::Make(Make {
            name: v[0].into(), side: v[1].into(), points: Span::read(v[2], 1)?.0, tiles: Span::read(v[3], 0)?.0,
            inwards: v[4] == "EXT-INT", random: (Span::read(v[5], 0)?.0, Span::read(v[6], 0)?.0),
        }),
        "DROP" => Line::Drop(Drop {
            lines: v[0].split('-').filter(|x| !x.is_empty()).map(String::from).collect(), places: places(v[1])?,
            count: Span::read(v[2], 1)?, troop: v[3].into(), tap_wait: Span::read(v[4], 0)?, place_wait: Span::read(v[5], 0)?,
            after: Span::read(v[6], 0)?,
        }),
        "WAIT" => Line::Wait(Span::read(v[0], 0)?),
        _ => Line::Recalc,
    })
}

pub fn parse(text: &str) -> Script {
    let (mut s, mut revenge) = (Script::default(), false);
    for (n, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        if raw.trim().is_empty() || raw.trim_start().starts_with([';', '#', '\'']) {
            continue;
        }
        let upper = raw.to_uppercase();
        let mut v: Vec<&str> = upper.split('|').map(str::trim).collect();
        v.resize(v.len().max(11), "");
        let (command, v) = (v[0], &v[1..]);
        match command {
            "" => revenge |= v[7].contains("REVENGE"),
            "SIDE" => {
                s.forced_side = v[7].into();
                s.by_townhall = v[6].parse::<i64>().is_ok_and(|w| w > 0);
            }
            "MAKE" | "DROP" | "WAIT" | "RECALC" => match line(command, v) {
                Some(l) => {
                    if command == "MAKE" && !v[7].is_empty() {
                        say!("[CSV] MAKE {}: building targets ({}) are not supported, using the side line", v[0], v[7]);
                    }
                    if command == "WAIT" && !v[1].is_empty() {
                        say!("[CSV] WAIT {}: break condition \"{}\" is not supported, waiting the full time", v[0], v[1]);
                    }
                    s.lines.push(l);
                }
                None => say!("[CSV] Line {} can't be read, skipped: {}", n + 1, raw.trim()),
            },
            _ => {}
        }
    }
    s.by_townhall &= !revenge;
    s
}

// ---- sides ----

/// The edges by their names, in the order of `EDGES`; which way is out.
const SIDES: [(&str, P); 4] = [("BOTTOM-LEFT", (-1.0, 1.0)), ("TOP-LEFT", (-1.0, -1.0)), ("TOP-RIGHT", (1.0, -1.0)), ("BOTTOM-RIGHT", (1.0, 1.0))];

const RELATIVE: [&str; 8] = ["FRONT-LEFT", "FRONT-RIGHT", "RIGHT-FRONT", "RIGHT-BACK", "LEFT-FRONT", "LEFT-BACK", "BACK-LEFT", "BACK-RIGHT"];
/// What the relative names mean per main side: edge and "upper half", in the order of `RELATIVE`.
const HALVES: [[(usize, bool); 8]; 4] = [
    [(0, true), (0, false), (3, false), (3, true), (1, false), (1, true), (2, true), (2, false)],
    [(1, true), (1, false), (0, true), (0, false), (2, true), (2, false), (3, true), (3, false)],
    [(2, false), (2, true), (1, true), (1, false), (3, true), (3, false), (0, false), (0, true)],
    [(3, false), (3, true), (2, false), (2, true), (0, false), (0, true), (1, false), (1, true)],
];

pub fn side_name(edge: usize) -> &'static str {
    SIDES[edge].0
}

fn half(name: &str, main: usize, dice: Dice) -> Option<(usize, bool)> {
    if name == "RANDOM" {
        return Some(HALVES[main][dice(0, 7) as usize]);
    }
    if let Some(i) = RELATIVE.iter().position(|r| *r == name) {
        return Some(HALVES[main][i]);
    }
    let (edge, end) = name.rsplit_once('-')?;
    Some((SIDES.iter().position(|s| s.0 == edge)?, end == "UP"))
}

impl Script {
    /// The edge to attack from, and why.
    pub fn main_side(&self, townhall: Option<Pt>, dice: Dice) -> (usize, String) {
        let forced = self.forced_side.as_str();
        if let Some(e) = SIDES.iter().position(|s| s.0 == forced) {
            return (e, format!("forced {forced}"));
        }
        if forced == "TOP" || forced == "BOT" {
            let right = dice(0, 1) == 1;
            return (match (forced == "TOP", right) { (true, false) => 1, (true, true) => 2, (false, false) => 0, _ => 3 }, format!("random {forced} half"));
        }
        if let Some(t) = townhall.filter(|_| self.by_townhall) {
            let (top, left) = ((t.1 as f64) < DIAMOND_MIDDLE.1, (t.0 as f64) < DIAMOND_MIDDLE.0);
            return (match (top, left) { (true, true) => 1, (true, false) => 2, (false, true) => 0, _ => 3 }, format!("Town Hall at {t:?}"));
        }
        (3, "default".into())
    }
}

/// The places of every MAKE line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    /// on the red line where it is known
    pub near: HashMap<String, Vec<Pt>>,
    /// on the outer edges, for what the game refuses
    pub far: HashMap<String, Vec<Pt>>,
}

/// Above the cards, off the loot and the End Battle button.
fn free(p: P) -> bool {
    (5.0..=1595.0).contains(&p.0) && (30.0..=725.0).contains(&p.1)
        && !((0.0..=240.0).contains(&p.0) && ((40.0..=250.0).contains(&p.1) || (620.0..=900.0).contains(&p.1)))
}

fn places_of(m: &Make, (edge, upper): (usize, bool), red: Option<&RedLine>, dice: Dice) -> Vec<Pt> {
    let (a, b) = EDGES[edge];
    let (mid, high, low) = (geo::middle((a, b)), if a.1 < b.1 { a } else { b }, if a.1 < b.1 { b } else { a });
    let corner = if upper { high } else { low };
    let (start, end) = if m.inwards { (corner, mid) } else { (mid, corner) };
    let out = SIDES[edge].1;
    let r = (dice(0, m.random.0.abs()) as f64 * SCALE, dice(0, m.random.1.abs()) as f64 * SCALE);
    let n = m.points.clamp(1, 200);
    (0..n).map(|i| {
        let p = geo::between(start, end, (i as f64 + 0.5) / n as f64);
        let p = red.map_or(p, |l| l.move_in(edge, p));
        let px = m.tiles.clamp(-200, 200) as i32 * TILE;
        let at = |px: i32| (p.0 + out.0 * (px as f64 + r.0), p.1 + out.1 * (px as f64 + r.1));
        // away from the village only as far as a tap may go; into it, for spells, always the whole way
        let q = if px > 0 { (0..=px).rev().map(at).find(|q| free(*q)).unwrap_or(at(0)) } else { at(px) };
        (q.0.round_ties_even() as i32, q.1.round_ties_even() as i32)
    }).collect()
}

/// Work out every MAKE line for an attack from this edge.
pub fn lines(s: &Script, main: usize, red: Option<&RedLine>, dice: Dice) -> Lines {
    let mut out = Lines::default();
    for l in &s.lines {
        let Line::Make(m) = l else { continue };
        let Some(h) = half(&m.side, main, dice) else {
            say!("[CSV] MAKE {}: unknown side {}, skipped", m.name, m.side);
            continue;
        };
        let near = places_of(m, h, red, dice);
        let far = if red.is_some() { places_of(m, h, None, dice) } else { near.clone() };
        out.near.insert(m.name.clone(), near);
        out.far.insert(m.name.clone(), far);
    }
    out
}

impl Drop {
    /// How many on every place: (place, number), in the order they are dropped.
    pub fn split(&self, count: i64) -> Vec<(i64, i64)> {
        let n = self.places.len().max(1) as i64;
        self.places.iter().enumerate().map(|(i, p)| (*p, count / n + ((i as i64) < count % n) as i64)).collect()
    }
}

/// The place `index` (from 1) of a line.
pub fn place(line: &[Pt], index: i64) -> Option<Pt> {
    line.get(usize::try_from(index - 1).ok()?).copied()
}

/// Short names of the scripts and the pictures of the cards.
pub fn card_name(short: &str) -> Option<&'static str> {
    NAMES.iter().find(|n| n.0 == short).map(|n| n.1)
}

const NAMES: &[(&str, &str)] = &[
    ("BARB", "troop_barbarian"), ("SBARB", "troop_super_barbarian"), ("ARCH", "troop_archer"),
    ("SARCH", "troop_super_archer"), ("GIANT", "troop_giant"), ("SGIANT", "troop_super_giant"),
    ("GOBL", "troop_goblin"), ("SGOBL", "troop_sneaky_goblin"), ("WALL", "troop_wall_breaker"),
    ("SWALL", "troop_super_wall_breaker"), ("BALL", "troop_balloon"), ("RBALL", "troop_rocket_balloon"),
    ("WIZA", "troop_wizard"), ("SWIZA", "troop_super_wizard"), ("HEAL", "troop_healer"), ("DRAG", "troop_dragon"),
    ("SDRAG", "troop_super_dragon"), ("PEKK", "troop_pekka"), ("BABYD", "troop_bdragon"),
    ("INFERNOD", "troop_inferno_dragon"), ("MINE", "troop_miner"), ("SMINE", "troop_super_miner"),
    ("EDRAG", "troop_edragon"), ("YETI", "troop_yeti"), ("RDRAG", "troop_dragon_rider"), ("ETITAN", "troop_titan"),
    ("ROOTR", "troop_root_rider"), ("THROW", "troop_thrower"), ("METEORG", "troop_meteor_golem"),
    ("MINI", "troop_minion"), ("SMINI", "troop_super_minion"), ("HOGS", "troop_hog_rider"),
    ("SHOGS", "troop_super_hog_rider"), ("VALK", "troop_valkyrie"), ("SVALK", "troop_super_valkyrie"),
    ("GOLE", "troop_golem"), ("WITC", "troop_witch"), ("SWITC", "troop_super_witch"), ("LAVA", "troop_lava_hound"),
    ("ICEH", "troop_ice_hound"), ("BOWL", "troop_bowler"), ("SBOWL", "troop_super_bowler"),
    ("HUNT", "troop_head_hunter"), ("APPWARD", "troop_warden_prince"), ("DRUID", "troop_druid"),
    ("FURN", "troop_furnace"), ("RUINW", "troop_ruin_witch"), ("ERIDER", "event_elephantrider"),
    ("GGIANT", "event_giantgiant"), ("KANE", "event_kane"), ("YEET", "event_yeeter"),
    ("YUNDER", "event_yetiundertaker"), ("KICKER", "event_barbariankicker"), ("GTHROW", "event_giantthrower"),
    ("BROOM", "event_broomwitch"), ("MECHA", "event_mecha"), ("ICEMINI", "event_iceminion"), ("ICEG", "event_icegolem"),
    ("PARTYWIZ", "event_partywizard"), ("FIRE", "event_firecracker"), ("RAMR", "event_ramrider"),
    ("PBARB", "event_pumpkinbarbarian"), ("ROYALG", "event_royalghost"), ("BARCHER", "event_barcher"),
    ("HOGWIZ", "event_hogwizard"), ("LAVALOON", "event_lavaloon"), ("TTHROW", "event_totemthrower"),
    ("WITCHG", "event_witchgolem"), ("SBARREL", "event_skeletonbarrel"), ("ADRAG", "event_azuredragon"),
    ("GDRAG", "event_goldendragon"), ("LSPELL", "spell_zap"), ("HSPELL", "spell_heal"), ("RSPELL", "spell_rage"),
    ("JSPELL", "spell_jump"), ("FSPELL", "spell_freeze"), ("CSPELL", "spell_clone"), ("ISPELL", "spell_invis"),
    ("RESPELL", "spell_recall"), ("RVSPELL", "spell_revive"), ("TSPELL", "spell_totem"), ("PSPELL", "spell_poison"),
    ("ESPELL", "spell_equake"), ("HASPELL", "spell_haste"), ("SKSPELL", "spell_skeleton"), ("BTSPELL", "spell_bats"),
    ("OGSPELL", "spell_overgrowth"), ("IBSPELL", "spell_iceblock"), ("ASPELL", "spell_angry"), ("KING", "hero_king"),
    ("QUEEN", "hero_queen"), ("PRINCE", "hero_prince"), ("WARDEN", "hero_warden"), ("CHAMPION", "hero_rc"),
    ("DUKE", "hero_duke"), ("WALLW", "siege_wrecker"), ("BATTLEB", "siege_blimp"), ("STONES", "siege_slammer"),
    ("SIEGEB", "siege_barracks"), ("LOGL", "siege_loglauncher"), ("FLAMEF", "siege_flame"), ("BATTLED", "siege_drill"),
    ("TROOPL", "siege_launcher"), ("SKYW", "siege_wagon"),
];
