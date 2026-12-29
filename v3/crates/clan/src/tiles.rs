//! Reading the Clan Games window: which challenges are there, which one runs, how many points.
use crate::{around, challenges, middle, share};
use core3::{points as p, Area, Frame, Pt, Tpl, Vision};
use imgproc::{hsv, in_range, outer_boxes, scale, threshold, Interp};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// Left edges of the four columns.
const COLUMNS: [i32; 4] = [603, 796, 989, 1183];
const HEIGHT: std::ops::RangeInclusive<i32> = 180..=235;
/// Right pictures score 0.86 to 1.0 on their tile, the best wrong one 0.83 while the right one is at 0.94 or more.
const SURE: f32 = 0.80;
const LEAD: f32 = 0.05;
/// The running challenge pulses, so its picture fits less well.
const RUNNING: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Home,
    BuilderBase,
    Running,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub kind: Kind,
    /// picture name, None when no challenge fits well enough
    pub name: Option<String>,
    pub score: f32,
    /// 0 when they can't be read
    pub points: i64,
    pub at: Pt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub x: i32,
    pub y: i32,
    pub h: i32,
    pub kind: Kind,
}

impl Edge {
    fn middle(&self) -> Pt {
        (self.x + 82, self.y + self.h / 2)
    }
}

/// The whole tiles on the page by the colour of their frame: blue is a home village challenge, dark teal one of the
/// Builder Base, yellow the running one, red one that failed. Tiles that are greyed out have no colour.
pub fn edges(f: &Frame) -> Vec<Edge> {
    let (top, bottom) = (p::CLAN_GAMES_REGION.1, p::CLAN_GAMES_REGION.3);
    let mut out = vec![];
    for x in COLUMNS {
        let line = hsv(&f.crop((x + 7, top, x + 8, bottom)));
        let mut on: Vec<bool> = line.d.chunks_exact(3).map(|c| c[1] > 110 && c[2] > 60).collect();
        // the frame has thin dark and white spots
        for i in 6..on.len() {
            if on[i] && !on[i - 1] && on[i - 6..i - 1].contains(&true) {
                on[i - 5..i].fill(true);
            }
        }
        let mut i = 0;
        while i < on.len() {
            let n = on[i..].iter().take_while(|v| **v == on[i]).count();
            if on[i] && HEIGHT.contains(&(n as i32)) {
                let median = |channel: usize| {
                    let mut v: Vec<u8> = (i..i + n).map(|y| line.px(0, y)[channel]).collect();
                    v.sort_unstable();
                    v[n / 2]
                };
                let kind = match (median(0), median(1)) {
                    (0..=9 | 171.., _) => Kind::Failed,
                    (..=39, _) => Kind::Running,
                    (_, 191..) => Kind::BuilderBase,
                    _ => Kind::Home,
                };
                out.push(Edge { x, y: top + i as i32, h: n as i32, kind });
            }
            i += n;
        }
    }
    out
}

fn is_challenge(name: &str) -> bool {
    ["cg_", "cgarmy_", "cgspell_", "cgsuper_", "cghero_"].iter().any(|s| name.starts_with(s))
}

/// Every challenge picture, in colour: many differ by colour only.
fn pictures(v: &Vision) -> std::sync::Arc<core3::vision::Group> {
    v.group("clangames")
}

/// The tiles on the page with the name and the points of those of the home village.
pub fn read(v: &Vision, f: &Frame) -> Vec<Tile> {
    edges(f).iter().map(|e| {
        let mut tile = Tile { kind: e.kind, name: None, score: 0.0, points: 0, at: e.middle() };
        if e.kind == Kind::Home {
            if let Some((name, score)) = name_of(v, f, (e.x - 8, e.y - 12, e.x + 176, e.y + e.h + 8)) {
                (tile.name, tile.score) = (Some(name), score);
                tile.points = points(v, f, (e.x + 8, e.y + e.h - 50, e.x + 130, e.y + e.h - 12));
            }
        }
        tile
    }).collect()
}

fn name_of(v: &Vision, f: &Frame, area: Area) -> Option<(String, f32)> {
    let group = pictures(v);
    let list: Vec<&Tpl> = group.values().filter(|t| is_challenge(&t.name)).collect();
    let scores: Vec<(f32, &str)> = list.par_iter().filter_map(|t| f.best(&t.img, area).map(|h| (h.score, t.name.as_str()))).collect();
    let mut best: BTreeMap<String, (f32, &str)> = BTreeMap::new();
    for (score, name) in scores {
        let b = best.entry(challenges::family(name)).or_insert((score, name));
        if score > b.0 {
            *b = (score, name);
        }
    }
    let mut ranked: Vec<(f32, &str)> = best.into_values().collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (score, name) = *ranked.first()?;
    let next = ranked.get(1).map_or(0.0, |n| n.0);
    (score >= SURE && score - next >= LEAD).then(|| (name.to_string(), score))
}

/// White digits in an area, '?' for one that can't be read.
fn digits(v: &Vision, f: &Frame, area: Area, heights: std::ops::RangeInclusive<i32>, narrowest: i32) -> String {
    let white = in_range(&f.crop(area), &[200; 3], &[255; 3]);
    let mut boxes = outer_boxes(&white);
    boxes.sort();
    boxes.iter().filter(|b| heights.contains(&b.h) && b.w >= narrowest).map(|b| {
        let big = scale(&white.crop_rect(*b), 2.0, 2.0, Interp::Linear);
        v.digit_ui(&threshold(&big, 128, 255, 0).border(4, 0)).unwrap_or('?')
    }).collect()
}

/// The points on the green strip of a tile.
fn points(v: &Vision, f: &Frame, area: Area) -> i64 {
    let n = digits(v, f, area, 16..=30, 5).parse().unwrap_or(0);
    if (50..=1000).contains(&n) && n % 10 == 0 { n } else { 0 }
}

/// Your own points in these Clan Games, from "Your Score: 1648/10000".
pub fn own_points(v: &Vision, f: &Frame) -> Option<i64> {
    score_line(&digits(v, f, (205, 797, 450, 830), 14..=32, 4))
}

/// The slash is read as a 7 or a 1. The most you can get is 4000, 5000 or 10000.
fn score_line(text: &str) -> Option<i64> {
    let most = |t: &str| t == "10000" || (t.len() == 4 && t.ends_with("000") && !t.starts_with('0'));
    (1..=5).rev().find_map(|n| {
        let (own, rest) = (text.get(..n)?, text.get(n..)?);
        let rest = rest.strip_prefix(['7', '1', '?']).filter(|r| most(r))?;
        let (own, rest): (i64, i64) = (own.parse().ok()?, rest.parse().ok()?);
        Some((own, rest))
    }).filter(|(own, most)| own <= most).map(|n| n.0)
}

/// A challenge is running. Its yellow gets darker and brighter all the time, so the frame of the tile counts too.
pub fn running(f: &Frame) -> bool {
    let spot = around(p::CLAN_GAMES_COLOR_TEST, 5, 5);
    share(f, spot, |h, s, v| (20..=28).contains(&h) && (150..=220).contains(&s) && v >= 200) > 0.05
        || edges(f).iter().any(|e| e.kind == Kind::Running)
}

/// Where to tap a challenge that failed.
pub fn failed(f: &Frame) -> Option<Pt> {
    let spot = p::CLAN_GAMES_COLOR_TEST;
    if share(f, around(spot, 5, 5), |h, s, v| (h <= 5 || h >= 175) && s >= 180 && v >= 200) > 0.05 {
        return Some(spot);
    }
    edges(f).iter().find(|e| e.kind == Kind::Failed).map(Edge::middle)
}

/// The green check on a challenge that was just completed.
pub fn checked(f: &Frame) -> bool {
    share(f, (650, 205, 725, 285), |h, s, v| (39..62).contains(&h) && s > 150 && v > 150) >= 0.1
}

pub fn all_done(v: &Vision, f: &Frame) -> bool {
    v.find(f, "cg_finished", 0.85, p::CLAN_GAMES_FINISHED_REGION).is_some()
}

/// Which challenge is running.
pub fn running_name(v: &Vision, f: &Frame) -> Option<(String, f32)> {
    best_in(v, f, p::CLAN_GAMES_ACTIVE_REGION, RUNNING, |_| true).map(|(name, _, score)| (name, score))
}

/// The best of the pictures that are wanted anywhere in an area.
pub fn best_in(v: &Vision, f: &Frame, area: Area, needed: f32, wanted: impl Fn(&str) -> bool) -> Option<(String, Pt, f32)> {
    let group = pictures(v);
    let (name, hit) = v.best_of(f, group.values().filter(|t| is_challenge(&t.name) && wanted(&t.name)), area)?;
    (hit.score >= needed).then(|| (name.to_string(), hit.centre(), hit.score))
}

/// The first tile, where the running challenge always is.
pub fn first_tile() -> Pt {
    middle(p::CLAN_GAMES_ACTIVE_REGION)
}

#[cfg(test)]
mod tests {
    use super::score_line;

    #[test]
    fn own_points_need_the_whole_line() {
        assert_eq!(score_line("1648710000"), Some(1648));
        assert_eq!(score_line("0?4000"), Some(0));
        assert_eq!(score_line("400014000"), Some(4000));
        assert_eq!(score_line("4900?4000"), None, "more than possible: misread");
        assert_eq!(score_line("1648"), None);
        assert_eq!(score_line("16?8710000"), None);
        assert_eq!(score_line(""), None);
    }
}
