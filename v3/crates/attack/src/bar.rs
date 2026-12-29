//! The cards at the bottom of a battle: what is there, where, how many. Everything is read from one screenshot.
//! A card's `x` is its middle on the screen.
use core3::{Area, Frame, Pt, Vision};
use imgproc::{close, hsv, resize, Img, Interp};
use rayon::prelude::*;

pub const REGION: Area = core3::points::TROOP_BAR_REGION;
/// the row the cards are read and tapped on
pub const ROW: i32 = 811;
/// first row of the colours kept in `Look`
const TOP: i32 = 710;
const SMALL: f64 = 0.8;
/// plain likeness of a siege machine to its picture: the right one gets 0.8 and more, the others up to 0.65
const SIEGE_SURE: f32 = 0.72;

/// closer than this to the card of a hero on the map there is no other card
pub const NEAR_HERO: i32 = 65;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Troop,
    Spell,
    Hero,
    Siege,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub kind: Kind,
    /// file name of its picture ("troop_dragon"), empty for a card without a picture
    pub name: String,
    pub x: i32,
    pub y: i32,
    /// None: no number that can be read (used up, or hidden)
    pub count: Option<i64>,
}

impl Card {
    pub fn at(&self) -> Pt {
        (self.x, self.y)
    }

    pub fn n(&self) -> i64 {
        self.count.unwrap_or(0).max(0)
    }

    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }

    pub fn known(&self) -> bool {
        !self.name.is_empty()
    }

    /// The name for the log.
    pub fn title(&self) -> String {
        match self.name.split_once('_') {
            Some((_, n)) => n.into(),
            None => format!("card without a picture (x={})", self.x),
        }
    }
}

pub fn kind_of(name: &str) -> Kind {
    match name.split('_').next() {
        Some("hero") => Kind::Hero,
        Some("spell") => Kind::Spell,
        Some("siege") => Kind::Siege,
        _ => Kind::Troop,
    }
}

/// A card seen by its frame alone: coloured bottom edge, black shadow, header across the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
    pub small: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hero {
    /// on the map, the ability can be used
    Ready,
    /// on the map, the ability is used up or not back yet
    Used,
}

fn within(v: u8, lo: u8, hi: u8) -> bool {
    (lo..=hi).contains(&v)
}

fn median(mut v: Vec<u8>) -> f64 {
    v.sort_unstable();
    if v.is_empty() { 0.0 } else { (v[(v.len() - 1) / 2] as f64 + v[v.len() / 2] as f64) / 2.0 }
}

/// The colours (hue, saturation, brightness) of the card rows of one screenshot.
pub struct Look<'a> {
    pub f: &'a Frame,
    hsv: Img,
}

impl<'a> Look<'a> {
    pub fn new(f: &'a Frame) -> Look<'a> {
        Look { f, hsv: hsv(&f.crop((0, TOP, f.w as i32, 900))) }
    }

    fn px(&self, x: i32, y: i32) -> [u8; 3] {
        let i = ((y - TOP) as usize * self.hsv.w + x as usize) * 3;
        [self.hsv.d[i], self.hsv.d[i + 1], self.hsv.d[i + 2]]
    }

    fn cut(&self, a: Area) -> Area {
        let w = self.hsv.w as i32;
        (a.0.clamp(0, w), a.1.clamp(TOP, TOP + self.hsv.h as i32), a.2.clamp(0, w), a.3.clamp(TOP, TOP + self.hsv.h as i32))
    }

    fn all(&self, a: Area) -> impl Iterator<Item = [u8; 3]> + '_ {
        let a = self.cut(a);
        (a.1..a.3).flat_map(move |y| (a.0..a.2).map(move |x| self.px(x, y)))
    }

    /// How much of an area has such a colour, 0 to 1.
    fn share(&self, a: Area, test: impl Fn([u8; 3]) -> bool) -> f64 {
        let (n, hits) = self.all(a).fold((0, 0), |s, p| (s.0 + 1, s.1 + test(p) as i32));
        if n == 0 { 0.0 } else { hits as f64 / n as f64 }
    }

    fn mid(&self, a: Area, channel: usize) -> f64 {
        median(self.all(a).map(|p| p[channel]).collect())
    }

    // ---- card frames ----

    /// Cards by their frame, left to right; also those without a picture, half hidden or selected. Not the raised ones of
    /// heroes on the map.
    pub fn slots(&self) -> Vec<Slot> {
        let mut out: Vec<Slot> = vec![];
        if (self.f.w, self.f.h) != (1600, 900) {
            return out;
        }
        for bottom in [889, 888, 890, 891, 887, 892] {
            let edge = Img { w: 1600, h: 1, c: 1, d: (0..1600).map(|x| {
                let (light, dark) = (self.px(x, bottom - 4), self.px(x, bottom)[2]);
                (light[2] > 80 && light[1] > 65 && dark < 70 && light[2] as i32 - dark as i32 > 48) as u8
            }).collect() };
            let edge = close(&edge, 5, 1).d;
            let mut start = None;
            for x in 0..=1600 {
                let on = x < 1600 && edge[x] > 0;
                match (on, start) {
                    (true, None) => start = Some(x),
                    (false, Some(s)) => {
                        start = None;
                        let (width, middle) = (x - s, ((s + x) / 2) as i32);
                        if !(65..=114).contains(&width) || out.iter().any(|c| (c.x - middle).abs() < 65) {
                            continue;
                        }
                        let sizes = if width >= 86 { [false, true] } else { [true, false] };
                        if let Some(slot) = sizes.iter().find_map(|&small| self.slot(middle, bottom, small)) {
                            out.push(slot);
                        }
                    }
                    _ => {}
                }
            }
        }
        out.sort_by_key(|c| c.x);
        out
    }

    fn slot(&self, x: i32, bottom: i32, small: bool) -> Option<Slot> {
        let scale = if small { SMALL } else { 1.0 };
        let size = |v: f64| (v * scale).round_ties_even() as i32;
        let (half, top) = (size(43.0), bottom - size(146.0));
        if x < half || x + half > 1600 {
            return None;
        }
        // the darkest of three rows is the line above the header; a raised card has none here
        let border = |limit: u8| (top - 2..=top).map(|y| self.share((x - half, y, x + half, y + 1), |p| p[2] < limit)).fold(0.0, f64::max);
        if border(85) < 0.68 {
            return None;
        }
        let header = (x - half, top + 2, x + half, top + 6);
        let purple = |p: [u8; 3]| within(p[0], 117, 139);
        let kind = if self.share(header, |p| purple(p) && p[2] < 176 && p[1] > 175) > 0.50 {
            if border(68) < 0.60 {
                return None;
            }
            Kind::Hero
        } else if self.share(header, |p| within(p[0], 88, 99) && p[2] > 130 && p[1] > 100) > 0.65 {
            Kind::Siege
        } else {
            // these always have a number: white digits right of the middle
            let columns = (x..x + size(52.0)).filter(|&c| {
                self.all((c, top + 3, c + 1, top + size(29.0))).filter(|p| p[1] < 55 && p[2] > 208).count() >= 3
            }).count();
            if (columns as f64) < 12.0 * scale {
                return None;
            }
            let usual = |p: [u8; 3]| (within(p[0], 100, 112) || p[0] >= 172 || p[0] <= 6 || within(p[0], 53, 70)) && p[1] > 100 && p[2] > 130;
            if self.share(header, |p| purple(p) && p[2] > 180 && p[1] > 95) > 0.48 {
                Kind::Spell
            } else if self.share(header, usual) > 0.48 || self.other_header(header) {
                Kind::Troop
            } else {
                return None;
            }
        };
        Some(Slot { x, y: bottom - size(78.0), kind, small })
    }

    /// Event troops have headers of their own, for example silver. Any plain bright one is a troop, unless it has the
    /// colour of a spell, a hero or a siege machine. A used card has a dark grey one.
    fn other_header(&self, a: Area) -> bool {
        if self.mid(a, 2) < 185.0 {
            return false;
        }
        if self.mid(a, 1) < 60.0 {
            return self.share(a, |p| p[1] < 75 && p[2] > 175) > 0.6;
        }
        let hue = self.mid(a, 0) as i32;
        if (86..=99).contains(&hue) || (113..=140).contains(&hue) {
            return false;
        }
        self.share(a, |p| {
            let d = (p[0] as i32 - hue).abs();
            d.min(180 - d) <= 6 && p[1] > 60 && p[2] > 150
        }) > 0.6
    }

    // ---- one card ----

    fn body(at: Pt) -> Area {
        (at.0 - 57, at.1 - 10, at.0 + 23, at.1 + 45)
    }

    /// A card that is used up is grey.
    pub fn is_grey(&self, at: Pt) -> bool {
        self.share(Self::body(at), |p| p[1] > 80) < 0.15
    }

    /// The colour of the strip along the top of a card: its kind, or "used" when grey.
    fn header_kind(&self, x: i32) -> Header {
        let a = (x - 62, 752, x - 19, 768);
        let vivid = |p: [u8; 3]| p[1] >= 100 && p[2] >= 130;
        if self.share(a, |p| vivid(p) && within(p[0], 122, 130)) >= 0.35 {
            Header::Spell
        } else if self.share(a, |p| vivid(p) && (within(p[0], 101, 109) || within(p[0], 55, 66) || p[0] >= 176 || p[0] <= 2)) >= 0.5 {
            Header::Troop
        } else if self.share(a, |p| p[1] < 40 && p[2] < 130) >= 0.8 {
            Header::Used
        } else {
            Header::Other
        }
    }

    /// Is the hero of the card near `x` on the map? His card then stands higher, with a health bar inside its top edge and
    /// a frame that is purple while the ability is ready and black afterwards.
    fn raised(&self, x: i32) -> Option<Hero> {
        (x - 7..=x + 7).filter(|c| *c >= 54 && c + 54 <= self.hsv.w as i32).find_map(|c| {
            let sides = [(c - 53, 720, c - 49, 733), (c + 49, 720, c + 53, 733)];
            let ready = |p: [u8; 3]| within(p[0], 122, 137) && p[1] > 200 && p[2] > 45 && p[2] < 150;
            let used = |p: [u8; 3]| p[1] < 45 && p[2] < 65;
            // one side is enough: a part of the picture can cover the other one
            let state = if sides.iter().any(|s| self.share(*s, ready) > 0.6) {
                let rim = self.share((c - 42, 884, c + 42, 888), |p| within(p[0], 118, 130) && p[1] > 110 && p[2] > 110);
                (rim > 0.75).then_some(Hero::Ready)
            } else {
                sides.iter().all(|s| self.share(*s, used) > 0.6).then_some(Hero::Used)
            }?;
            let health = |p: [u8; 3]| (p[0] <= 62 || p[0] >= 174) && p[1] > 180 && p[2] > 130;
            let filled = (c - 42..c - 32).filter(|&x| self.all((x, 718, x + 1, 728)).any(health)).count();
            (filled >= 4).then_some(state)
        })
    }

    pub fn hero(&self, x: i32) -> Option<Hero> {
        // a hero still in the bar has a dark purple header: don't take the raised edge of the next card for his
        let header = (x - 28, 746, x + 28, 749);
        let purple = self.share(header, |p| within(p[0], 117, 139) && p[1] > 175 && p[2] < 176) > 0.55;
        if purple && (self.mid((x - 28, 742, x + 28, 744), 2) - self.mid(header, 2)).abs() > 15.0 {
            return None;
        }
        self.raised(x)
    }

    /// A hero's card in colour that is not raised: he can still be dropped.
    pub fn hero_waits(&self, at: Pt) -> bool {
        self.hero(at.0).is_none() && self.share(Self::body(at), |p| p[1] > 80) > 0.2
    }

    /// Heroes on the map, by the place of their card.
    pub fn heroes_out(&self) -> Vec<(i32, Hero)> {
        let (mut out, mut x) = (vec![], 54);
        while x <= self.hsv.w as i32 - 54 {
            let state = self.raised(x);
            out.extend(state.map(|s| (x, s)));
            x += if state.is_some() { 110 } else { 12 };
        }
        out
    }

    /// Heroes on the map with their ability ready.
    pub fn ready_heroes(&self) -> Vec<i32> {
        self.heroes_out().into_iter().filter(|h| h.1 == Hero::Ready).map(|h| h.0).collect()
    }

    /// Is the siege machine of the card at `x` out? Its card is taller then, or grey once it is destroyed.
    pub fn siege_is_out(&self, x: i32) -> bool {
        let body = (x - 57, 755, x + 23, 880);
        let (n, sum) = self.all(body).fold((0u32, 0u32), |s, p| (s.0 + 1, s.1 + p[1] as u32));
        if n > 0 && (sum as f64 / n as f64) < 30.0 {
            return true;
        }
        let colour = |y1, y2| {
            let c = self.f.crop((x - 52, y1, x + 18, y2));
            [0, 1, 2].map(|i| median(c.channel(i).d))
        };
        let (card, above) = (colour(746, 752), colour(733, 737));
        card.iter().zip(&above).all(|(a, b)| (a - b).abs() < 35.0)
    }

    /// Left and right end of every white number in the bar. `art`: also with white right below it (a drawing), to be
    /// checked by the caller.
    fn labels(&self, y: i32, small: bool, art: bool) -> Vec<(i32, i32)> {
        let (y1, y2) = label_rows(y, small);
        let white = |x: i32, a: i32, b: i32| self.all((x, a, x + 1, b)).filter(|p| p[2] >= 200 && p[1] <= 60).count() >= 3;
        let (mut out, mut run) = (vec![], None::<(i32, i32)>);
        for x in REGION.0..REGION.2 + 12 {
            if x < REGION.2 && white(x, y1, y2) && (art || !white(x, y2 + 4, y2 + 24)) {
                run = Some((run.map_or(x, |r| r.0), x));
            } else if let Some(r) = run.filter(|r| x - r.1 > 9) {
                out.push(r);
                run = None;
            }
        }
        out.retain(|r| (16..=78).contains(&(r.1 - r.0)));
        out
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Header {
    Spell,
    Troop,
    Used,
    Other,
}

fn label_rows(y: i32, small: bool) -> (i32, i32) {
    let bottom = y - if small { 25 } else { 35 };
    (bottom - 34, bottom)
}

/// The number in the top right corner of a card, None when there is none to read.
pub fn count(v: &Vision, f: &Frame, at: Pt, small: bool) -> Option<i64> {
    let (y1, y2) = label_rows(at.1, small);
    let (mask, mut boxes) = v.glyphs(&f.crop((at.0 + 1, y1, at.0 + 55, y2)), core3::vision::WHITE);
    // the white outline of a selected card runs the whole height and looks like a 1
    boxes.retain(|b| (b.h as f64) < 0.85 * mask.h as f64);
    v.number(&mask, &boxes)
}

/// Units left on a card that is certainly there: at least one, even when the number can't be read.
pub fn stack(v: &Vision, f: &Frame, s: &Slot, small: bool) -> i64 {
    [0, -4, 4].iter().find_map(|d| count(v, f, (s.x + d, s.y), small).filter(|n| (1..=300).contains(n))).unwrap_or(1)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub cards: Vec<Card>,
    /// drawn at 80 %: that is how the game fits more cards in
    pub small: bool,
}

/// Cards that look like their picture, each with its score. A spell can be there twice: the army's and the Clan Castle's.
fn by_picture(v: &Vision, f: &Frame, small: bool) -> Vec<(Card, f32)> {
    let group = v.group("tabs");
    let list: Vec<_> = group.values().filter(|t| t.name != "siege_none").collect();
    let look = |t: &&core3::Tpl| -> Vec<(Card, f32)> {
        let shrunk;
        let img = if small {
            let part = |n: usize| (n as f64 * SMALL).round_ties_even() as usize;
            shrunk = resize(&t.img, part(t.img.w), part(t.img.h), Interp::Area);
            &shrunk
        } else {
            &t.img
        };
        let kind = kind_of(&t.name);
        let needed = match kind {
            Kind::Hero | Kind::Spell => 0.8,
            Kind::Siege => SIEGE_SURE,
            Kind::Troop if t.name.starts_with("troop_") => 0.9,
            Kind::Troop => 0.75,
        };
        let hits = if kind == Kind::Spell {
            let apart = (img.w.max(img.h) as f64 * 0.6) as i32;
            f.all(img, REGION, needed, apart, apart)
        } else {
            f.best(img, REGION).filter(|h| h.score >= needed).into_iter().collect()
        };
        hits.iter().take(2).map(|h| {
            let (x, y) = h.centre();
            (Card { kind, name: t.name.clone(), x, y, count: None }, h.score)
        }).collect()
    };
    // the first one alone: the others then find the sums and the spectrum of the bar ready
    let mut out: Vec<(Card, f32)> = list.first().map(look).unwrap_or_default();
    out.extend(list.get(1..).unwrap_or(&[]).par_iter().map(look).collect::<Vec<_>>().into_iter().flatten());
    // there is one siege machine: the best, and only when no other card lies there
    let best = out.iter().filter(|c| c.0.kind == Kind::Siege).max_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0.clone());
    let near = if small { 36 } else { 45 };
    let best = best.filter(|s| !out.iter().any(|c| c.0.kind != Kind::Siege && (c.0.x - s.x).abs() < near));
    out.retain(|c| c.0.kind != Kind::Siege || best.as_ref() == Some(&c.0));
    out
}

impl Bar {
    /// Read the bar. `small` remembers its size once that is certain.
    pub fn read(v: &Vision, f: &Frame, small: &mut Option<bool>) -> Bar {
        let look = Look::new(f);
        let slots = look.slots();
        if slots.len() >= 2 && slots.iter().all(|s| s.small == slots[0].small) {
            *small = Some(slots[0].small);
        }
        let (size, found) = match *small {
            Some(s) => (s, by_picture(v, f, s)),
            None => {
                let (a, b) = (by_picture(v, f, false), by_picture(v, f, true));
                let worth = |l: &Vec<(Card, f32)>| (l.len(), l.iter().map(|c| c.1).sum::<f32>());
                if worth(&b) > worth(&a) { (true, b) } else { (false, a) }
            }
        };
        if !found.is_empty() {
            small.get_or_insert(size);
        }
        let mut bar = Bar { cards: found.into_iter().map(|c| c.0).collect(), small: size };
        bar.add_slots(&slots);
        for c in &mut bar.cards {
            if matches!(c.kind, Kind::Troop | Kind::Spell) {
                c.count = count(v, f, c.at(), size);
            }
        }
        let more = bar.without_picture(v, &look, &slots);
        bar.cards.extend(more);
        bar.cards.sort_by_key(|c| c.x);
        bar
    }

    /// Heroes and siege machines that match no picture (new, or half hidden) are known by their frame.
    fn add_slots(&mut self, slots: &[Slot]) {
        for s in slots {
            self.cards.retain(|c| c.kind != Kind::Siege || s.kind == Kind::Siege || (c.x - s.x).abs() >= 54);
            let missing = match s.kind {
                Kind::Hero => !self.cards.iter().any(|c| (c.x - s.x).abs() < 54),
                Kind::Siege => !self.cards.iter().any(|c| c.kind == Kind::Siege),
                _ => false,
            };
            if missing {
                let name = if s.kind == Kind::Hero { format!("hero_unknown_{}", s.x) } else { "siege_unknown".into() };
                self.cards.push(Card { kind: s.kind, name, x: s.x, y: s.y, count: None });
            }
        }
    }

    /// Troops and spells no picture matches: found by their white number, or by their frame. The order in the bar is
    /// troops, siege machine, heroes, spells.
    fn without_picture(&self, v: &Vision, look: &Look, slots: &[Slot]) -> Vec<Card> {
        let known = &self.cards;
        let counted: Vec<&Card> = known.iter().filter(|c| matches!(c.kind, Kind::Troop | Kind::Spell)).collect();
        let mut ys: Vec<i32> = if counted.is_empty() { known.iter().map(|c| c.y).collect() } else { counted.iter().map(|c| c.y).collect() };
        ys.sort_unstable();
        let y = ys.get(ys.len() / 2).copied().unwrap_or(ROW);
        let plain = look.labels(y, self.small, false);
        // how far right of its card's middle a number ends, learnt from the known cards; when all of those are used up
        // the middle of the number has to do
        let mut ends: Vec<i32> = counted.iter().flat_map(|c| plain.iter()
            .filter(|r| (c.x - 12..=c.x + 68).contains(&((r.0 + r.1) / 2))).map(|r| r.1 - c.x)).collect();
        ends.sort_unstable();
        let end = ends.get(ends.len() / 2).copied();
        let xs = |k: Kind| known.iter().filter(move |c| c.kind == k).map(|c| c.x);
        let heroes = xs(Kind::Hero).min().zip(xs(Kind::Hero).max());
        let first_spell = xs(Kind::Spell).min();
        let siege = xs(Kind::Siege).max();
        let mut out: Vec<Card> = vec![];
        // the small picture of his ability has a white edge that reads like a number
        let fighting = look.heroes_out();
        let art = look.labels(y, self.small, true).into_iter().filter(|r| !plain.contains(r)).map(|r| (r, false));
        for ((left, right), sure) in plain.iter().map(|r| (*r, true)).chain(art) {
            let mid = (left + right) as f64 / 2.0;
            // a number over a known card is that card's own, or white in its drawing
            if known.iter().any(|c| c.x as f64 - 62.0 < mid && mid < c.x as f64 + 43.0) {
                continue;
            }
            let x = end.map_or((mid - 28.0) as i32, |e| right - e);
            if !(47..=1587).contains(&x) || look.is_grey((x, y)) || fighting.iter().any(|h| (h.0 - x).abs() < NEAR_HERO)
                || known.iter().any(|c| c.kind != Kind::Siege && (c.x - x).abs() < 58) || out.iter().any(|c| (c.x - x).abs() < 58) {
                continue;
            }
            let Some(n) = count(v, look.f, (x, y), self.small).filter(|n| (1..=300).contains(n)) else { continue };
            let header = look.header_kind(x);
            if header == Header::Used || (!sure && header == Header::Other) {
                continue;
            }
            let among_heroes = heroes.is_some_and(|(a, b)| a - 40 < x && x < b + 40);
            // a card that may be a hero's is left alone: tapping it would use his ability
            let kind = match (header, heroes, first_spell) {
                (Header::Spell, ..) => Kind::Spell,
                (Header::Troop, ..) if !among_heroes => Kind::Troop,
                (_, _, Some(s)) if x > s => Kind::Spell,
                (_, Some((a, _)), Some(_)) if x > a - 40 => continue,
                (_, _, Some(_)) => Kind::Troop,
                (_, Some((_, b)), None) if x > b + 40 => Kind::Spell,
                (_, Some((a, _)), None) if x > a - 40 => continue,
                (_, None, None) if siege.is_some_and(|s| x > s) => continue,
                _ => Kind::Troop,
            };
            out.push(Card { kind, name: String::new(), x, y, count: Some(n) });
        }
        for s in slots.iter().filter(|s| matches!(s.kind, Kind::Troop | Kind::Spell)) {
            if known.iter().any(|c| (c.x - s.x).abs() < 55) {
                continue;
            }
            out.retain(|c| (c.x - s.x).abs() >= 55);
            out.push(Card { kind: s.kind, name: String::new(), x: s.x, y: s.y, count: Some(stack(v, look.f, s, self.small)) });
        }
        out
    }

    pub fn find(&self, name: &str) -> Option<&Card> {
        // of a spell's two cards the one that still has some
        self.cards.iter().filter(|c| c.name == name).max_by_key(|c| (c.n() > 0, -c.x))
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(move |c| c.kind == kind)
    }

    /// Units over all cards of this name.
    pub fn total(&self, name: &str) -> i64 {
        self.cards.iter().filter(|c| c.name == name).map(Card::n).sum()
    }

    pub fn siege(&self) -> Option<&Card> {
        self.of(Kind::Siege).next()
    }

    pub fn has_army(&self) -> bool {
        self.cards.iter().any(|c| matches!(c.kind, Kind::Troop | Kind::Hero))
    }

    /// How far the cards moved since `old`: a reward adds a card at the start, every other one then sits further right.
    pub fn moved_since(&self, old: &Bar) -> i32 {
        let mut d: Vec<i32> = self.cards.iter().filter(|c| c.known())
            .filter_map(|c| old.cards.iter().filter(|o| o.name == c.name).map(|o| c.x - o.x).min_by_key(|d| d.abs())).collect();
        d.sort_unstable();
        d.get(d.len() / 2).copied().unwrap_or(0)
    }
}

/// Where a known card is within 140 px of `x` (one picture, one screenshot).
pub fn near(v: &Vision, f: &Frame, name: &str, x: i32, small: bool) -> Option<Pt> {
    let group = v.group("tabs");
    let t = &group.get(name)?.img;
    let shrunk = small.then(|| imgproc::scale(t, SMALL, SMALL, Interp::Area));
    f.best(shrunk.as_ref().unwrap_or(t), (x - 140, 730, x + 140, 895)).filter(|h| h.score >= 0.8).map(|h| h.centre())
}
