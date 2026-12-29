//! The Forge beside the airship. Its window has a row of cards: first the free daily Capital Gold, then slots that turn
//! resources into Capital Gold ("Craft"). The Gold Pass slot is yellow, costs half and needs no builder; every other one
//! takes a builder for up to two days. Only buttons that read "Collect" or "Craft" are ever pressed: nothing here may
//! cost gems. Collecting and crafting are off unless their setting is on.
use crate::{keep_picture, no_extras, share, shore};
use core3::{lost, say, Area, Bot, Config, Frame, Pt, Res};
use imgproc::{hsv, in_range, scale, Field, Interp, Map};

const COLLECT: &str = "forge_collect";
const CRAFT: &str = "forge_craft";
const COLLECT_AGAIN: f64 = 4.0 * 3600.0;
const CRAFT_AGAIN: f64 = 1800.0;
const RETRY: f64 = 600.0;
const MOST_FAILS: u32 = 3;

const TITLE: Area = (640, 90, 960, 160);
const CLOSE: Pt = (1450, 125);
/// The buttons along the bottom of the cards.
const BUTTONS: Area = (131, 480, 1474, 584);
const NEXT_CARDS: (i32, i32, i32, i32, i32) = (1200, 400, 300, 400, 700);
const FIRST_CARDS: (i32, i32, i32, i32, i32) = (300, 400, 1300, 400, 700);
/// "Start Crafting?": one tab per resource, the price and the builder; both are red when there is not enough.
const QUESTION_TITLE: Area = (600, 190, 990, 245);
const QUESTION_CLOSE: Pt = (1160, 216);
const PRICE: Area = (515, 482, 676, 516);
const BUILDER: Area = (516, 528, 558, 560);
const CONFIRM: Area = (700, 600, 912, 692);
/// For sceneries that draw the workshop differently: its place as seen from the airship.
const FROM_AIRSHIP: Pt = (108, 39);
/// Right words score 0.87 and more, others up to 0.53.
const WORD: f32 = 0.75;
/// A storage this full may be turned into Capital Gold.
const FULL: f64 = 0.9;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Resource {
    Gold,
    Elixir,
    Dark,
}

impl Resource {
    const ALL: [Resource; 3] = [Resource::Gold, Resource::Elixir, Resource::Dark];

    fn tab(self) -> Pt {
        match self {
            Resource::Gold => (482, 348),
            Resource::Elixir => (637, 348),
            Resource::Dark => (792, 348),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Resource::Gold => "gold",
            Resource::Elixir => "elixir",
            Resource::Dark => "dark elixir",
        }
    }
}

#[derive(Default)]
struct Fails(u32);

fn wants(b: &Bot, setting: &str, timer: &str) -> bool {
    let c = b.cfg();
    c.on(setting) && !no_extras(&c) && b.due(timer)
}

/// The next visit may turn full storages into Capital Gold.
pub fn craft_due(b: &Bot) -> bool {
    wants(b, "FORGE_CRAFT", CRAFT)
}

pub fn due(b: &Bot) -> bool {
    wants(b, "FORGE_COLLECT", COLLECT) || craft_due(b)
}

/// Collect finished Capital Gold and, when allowed, make more from nearly full storages. Call it in the home village at
/// the usual zoom (`zoom::out_home`).
pub fn run(b: &Bot) -> Res<()> {
    let c = b.cfg();
    let (collect, craft) = (wants(b, "FORGE_COLLECT", COLLECT), craft_due(b));
    if !collect && !craft {
        return Ok(());
    }
    if collect {
        b.later(COLLECT, RETRY);
    }
    let (rich, builders) = if craft { spendable(b, &c, &b.grab()?) } else { (vec![], 0) };
    b.later(CRAFT, CRAFT_AGAIN);
    if !collect && rich.is_empty() {
        return Ok(());
    }
    let Some(drags) = open(b)? else {
        let fails = b.kept_own(|f: &mut Fails| {
            f.0 += 1;
            f.0
        });
        let wait = if fails < MOST_FAILS { RETRY } else { COLLECT_AGAIN };
        b.later(COLLECT, wait);
        b.later(CRAFT, wait);
        return Ok(());
    };
    b.kept_own(|f: &mut Fails| f.0 = 0);
    if c.on("FORGE_COLLECT") {
        match collect_all(b)? {
            0 => say!("[FORGE] No Capital Gold to collect now"),
            n => say!("[FORGE] Collected Capital Gold {n} time(s)"),
        }
        b.later(COLLECT, COLLECT_AGAIN);
    }
    if !rich.is_empty() {
        craft_all(b, rich, builders)?;
    }
    for _ in 0..3 {
        let f = b.grab()?;
        if b.vision.is_home(&f) && words(b, &f, TITLE, "forge_title", 1).is_empty() {
            break;
        }
        if !words(b, &f, QUESTION_TITLE, "forge_start_title", 1).is_empty() {
            b.tap(QUESTION_CLOSE)?;
            b.wait(1.0)?;
        }
        b.tap(CLOSE)?;
        b.wait(1.2)?;
    }
    shore::drag_back(b, &drags)
}

/// Nearly full resources, the fullest first, and how many builders the Forge may take. Walls come first: gold and elixir
/// wait while walls can still take them.
fn spendable(b: &Bot, c: &Config, f: &Frame) -> (Vec<Resource>, i64) {
    let fill = b.vision.storage_fill(f);
    let free = b.vision.builders_free(f).unwrap_or(0);
    let walls_first = c.on("UPGRADE_WALLS") && free > 0;
    let mut rich: Vec<(f64, Resource)> = fill.into_iter().zip(Resource::ALL).filter(|(n, r)| {
        *n >= FULL && !(walls_first && walls_want(b, *r))
    }).collect();
    rich.sort_by(|a, b| b.0.total_cmp(&a.0));
    (rich.into_iter().map(|r| r.1).collect(), (free - c.int("AUTO_UPGRADE_KEEP_BUILDERS").max(0)).max(0))
}

/// Could walls still take this? The wall upgrades set a timer per resource after a look that found nothing to do with it.
/// Without such a look the answer is yes, so nothing is spent that walls could use.
fn walls_want(b: &Bot, r: Resource) -> bool {
    r != Resource::Dark && b.next_like(&format!("walls Home {}", r.name())).is_none_or(|at| at <= b.now())
}

/// Places of a word, left to right. Only bright white letters count, so a window that lies darkened under another one is
/// not seen.
pub fn words(b: &Bot, f: &Frame, area: Area, key: &str, most: usize) -> Vec<Pt> {
    let Some(t) = b.vision.get(key) else { return vec![] };
    let here = Field::new(&in_range(&f.crop(area), &[225; 3], &[255; 3]));
    let word = in_range(&t.img, &[225], &[255]);
    let mut best: Option<(f32, Map, i32, i32)> = None;
    for s in [1.0, 0.95, 1.05, 0.9, 1.1, 0.8, 0.85] {
        let img = scale(&word, s, s, Interp::Linear);
        let m = here.scores(&img);
        let top = if m.d.is_empty() { 0.0 } else { m.min_max().max };
        if top > best.as_ref().map_or(0.0, |b| b.0) {
            best = Some((top, m, img.w as i32, img.h as i32));
        }
    }
    let Some((_, mut m, w, h)) = best else { return vec![] };
    let mut out = vec![];
    while out.len() < most {
        let top = m.min_max();
        if top.max < WORD {
            break;
        }
        let (x, y) = top.max_at;
        out.push((area.0 + x + w / 2, area.1 + y + h / 2));
        m.blank((x - w, y - h), (x + w - 1, y + h - 1), -1.0);
    }
    out.sort();
    out
}

fn wait_word(b: &Bot, area: Area, key: &str, seconds: f64) -> Res<Option<Pt>> {
    b.wait_until(seconds, 0.4, |b, f| Ok(words(b, f, area, key, 1).first().copied()))
}

/// Red text: not enough of it.
pub fn is_red(f: &Frame, area: Area) -> bool {
    let pixels = ((area.2 - area.0) * (area.3 - area.1)) as f64;
    share(f, area, |h, s, v| !(9..=171).contains(&h) && s > 90 && v > 200) * pixels > 40.5
}

/// The colour of a small spot, None when it is grey.
pub fn hue(f: &Frame, at: Pt) -> Option<u8> {
    let spot = hsv(&f.crop((at.0 - 4, at.1 - 4, at.0 + 5, at.1 + 5)));
    let median = |channel| {
        let mut v = spot.channel(channel).d;
        v.sort_unstable();
        v.get(v.len() / 2).copied().unwrap_or(0)
    };
    (median(1) > 90).then(|| median(0))
}

type Drags = Vec<(i32, i32, i32, i32)>;

/// Find the workshop on the shore and open its window. Returns the drags that were needed.
fn open(b: &Bot) -> Res<Option<Drags>> {
    let mut made = vec![];
    for d in std::iter::once(None).chain(shore::DRAGS.map(Some)) {
        if let Some(d) = d {
            shore::drag(b, d)?;
            made.push(d);
        }
        let f = b.grab()?;
        let seen = |pictures: &[&str]| shore::best(b, &f, pictures).filter(|s| s.0 >= 0.7).map(|s| s.1);
        let spot = seen(&shore::WORKSHOP).or_else(|| {
            seen(&shore::AIRSHIP).map(|s| (s.0 + FROM_AIRSHIP.0, s.1 + FROM_AIRSHIP.1)).filter(|s| s.0 < 1200 && s.1 < 780)
        });
        let Some(spot) = spot else { continue };
        b.tap(spot)?;
        let tapped = b.now();
        loop {
            if wait_word(b, TITLE, "forge_title", 1.0)?.is_some() {
                b.wait(0.6)?;
                return Ok(Some(made));
            }
            let (waited, f) = (b.now() - tapped, b.grab()?);
            if waited >= 4.0 && b.vision.is_home(&f) {
                break; // nothing opened
            }
            if shore::on_capital(b, &f) || waited >= 20.0 {
                // that was the airship: fly home, try another time
                return if shore::go_home(b)? { Ok(None) } else { lost("the way back from the Clan Capital was not found") };
            }
        }
        b.tap_away()?;
        b.wait(0.8)?;
    }
    say!("[FORGE] The Forge was not found");
    keep_picture(b, "forge_not_found")?;
    shore::drag_back(b, &made)?;
    Ok(None)
}

/// Press every "Collect" on both pages of cards. Returns how many worked.
fn collect_all(b: &Bot) -> Res<usize> {
    let mut done = 0;
    for page in 0..2 {
        if page > 0 {
            b.swipe(NEXT_CARDS)?;
            b.wait(1.2)?;
        }
        let mut found = words(b, &b.grab()?, BUTTONS, "forge_collect", 8);
        for _ in 0..8 {
            let Some(at) = found.first() else { break };
            b.tap(*at)?;
            b.wait(2.0)?;
            let left = words(b, &b.grab()?, BUTTONS, "forge_collect", 8);
            if left.len() >= found.len() {
                say!("[FORGE] \"Collect\" did nothing (no room for more Capital Gold?)");
                keep_picture(b, "forge_collect")?;
                break;
            }
            done += 1;
            found = left;
        }
    }
    b.swipe(FIRST_CARDS)?;
    b.wait(1.2)?;
    Ok(done)
}

#[derive(PartialEq)]
enum Crafted {
    Started,
    /// this resource can't be used
    NotThis,
    OtherSlot,
    Stop,
}

/// One craft for each of these resources.
fn craft_all(b: &Bot, mut rich: Vec<Resource>, mut builders: i64) -> Res<()> {
    for page in 0..2 {
        if page > 0 {
            if rich.is_empty() || builders <= 0 {
                break; // the Gold Pass slot is on the first page
            }
            b.swipe(NEXT_CARDS)?;
            b.wait(1.2)?;
        }
        let mut skip: Vec<i32> = vec![];
        while let Some(resource) = rich.first().copied() {
            let f = b.grab()?;
            // the yellow Gold Pass slot first; a grey button has no colour
            let slot = words(b, &f, BUTTONS, "forge_craft", 6).into_iter().filter(|p| !skip.contains(&(p.0 / 100)))
                .filter_map(|p| Some((!(15..=31).contains(&hue(&f, ((p.0 - 80).max(4), p.1))?), p)))
                .filter(|(needs_builder, _)| !needs_builder || builders > 0).min();
            let Some((needs_builder, at)) = slot else { break };
            match craft(b, at, resource, needs_builder)? {
                Crafted::Stop => return Ok(()),
                Crafted::OtherSlot => skip.push(at.0 / 100),
                Crafted::NotThis => {
                    rich.remove(0);
                }
                Crafted::Started => {
                    rich.remove(0);
                    builders -= needs_builder as i64;
                    skip.push(at.0 / 100);
                }
            }
        }
    }
    Ok(())
}

fn craft(b: &Bot, slot: Pt, r: Resource, needs_builder: bool) -> Res<Crafted> {
    b.tap(slot)?;
    if wait_word(b, QUESTION_TITLE, "forge_start_title", 4.0)?.is_none() {
        say!("[FORGE] \"Start Crafting?\" did not open");
        let f = keep_picture(b, "forge_no_craft")?;
        return Ok(if words(b, &f, TITLE, "forge_title", 1).is_empty() { Crafted::Stop } else { Crafted::OtherSlot });
    }
    b.wait(0.4)?;
    b.tap_small(r.tab())?;
    b.wait(1.0)?;
    let f = b.grab()?;
    let (x, y) = r.tab();
    let confirm = words(b, &f, CONFIRM, "forge_craft", 1).first().copied();
    let open = hue(&f, (x - 45, y - 45)).is_some_and(|h| (32..=60).contains(&h));
    let why_not = if !open {
        Some(format!("the {} tab did not open", r.name()))
    } else if is_red(&f, PRICE) {
        Some(format!("not enough {}", r.name()))
    } else if needs_builder && is_red(&f, BUILDER) {
        Some("no free builder".into())
    } else {
        confirm.is_none().then(|| "the Craft button was not recognised".into())
    };
    let (None, Some(confirm)) = (&why_not, confirm) else {
        say!("[FORGE] {}", why_not.unwrap_or_default());
        b.tap(QUESTION_CLOSE)?;
        b.wait(1.2)?;
        return Ok(Crafted::NotThis);
    };
    b.tap(confirm)?;
    // the window below is bright again: the question is gone
    if wait_word(b, TITLE, "forge_title", 4.0)?.is_some() {
        say!("[FORGE] Crafting Capital Gold with {}{}", r.name(), if needs_builder { "" } else { " (Gold Pass slot, no builder)" });
        b.wait(0.8)?;
        return Ok(Crafted::Started);
    }
    // a window nobody has seen yet, it may offer gems: keep a picture and leave
    say!("[FORGE] Craft was not accepted");
    keep_picture(b, "forge_stuck")?;
    Ok(Crafted::Stop)
}

