//! Loot Maxxing's places: the way round the base past the outer storages, the heroes' edges, and where spells meet the
//! troops. `loose` scatters everything like a hand does.
use crate::geometry::{self as geo, BASE_MIDDLE, EDGES, P};
use core3::Pt;

type Run = Vec<P>;

pub fn left_corner() -> P {
    geo::between(EDGES[0].1, EDGES[1].0, 0.5)
}

pub fn top_corner() -> P {
    geo::between(EDGES[1].1, EDGES[2].0, 0.5)
}

pub fn right_corner() -> P {
    geo::between(EDGES[2].1, EDGES[3].0, 0.5)
}

/// From a to b, evenly spread; the middle when not loose.
pub fn uniform(a: f64, b: f64, loose: bool) -> f64 {
    a + (b - a) * if loose { fastrand::f64() } else { 0.5 }
}

/// The same, mostly near the middle: the pauses of a hand.
pub fn likely(a: f64, b: f64, loose: bool) -> f64 {
    a + (b - a) * if loose { (fastrand::f64() + fastrand::f64()) / 2.0 } else { 0.5 }
}

fn gauss() -> f64 {
    (-2.0 * (1.0 - fastrand::f64()).ln()).sqrt() * (std::f64::consts::TAU * fastrand::f64()).cos()
}

/// On the map, above the cards.
fn clamp(p: P) -> Pt {
    (p.0.clamp(40.0, 1560.0) as i32, p.1.clamp(30.0, 690.0) as i32)
}

pub fn wobble(p: P, r: f64, loose: bool) -> Pt {
    if loose { clamp((p.0 + gauss() * r / 2.0, p.1 + gauss() * r / 2.5)) } else { clamp(p) }
}

/// Round the left corner, both bottom edges and the right corner. The bottom corner lies under the cards, so it is two runs.
pub fn way_round(loose: bool) -> [Run; 2] {
    let (l, r) = (left_corner(), right_corner());
    let (a, b) = (uniform(0.24, 0.36, loose), uniform(0.64, 0.76, loose));
    [vec![geo::between(l, EDGES[1].1, a), l, EDGES[0].0], vec![EDGES[3].1, r, geo::between(EDGES[2].0, r, b)]]
}

/// `n` places over the runs by their length, unevenly spaced when loose.
pub fn spread(runs: &[Run], n: usize, loose: bool) -> Vec<P> {
    if n == 0 {
        return vec![];
    }
    let long: Vec<f64> = runs.iter().map(|r| r.windows(2).map(|w| geo::dist(w[0], w[1])).sum()).collect();
    let total: f64 = long.iter().sum();
    let mut counts: Vec<usize> = long.iter().map(|l| ((n as f64 * l / total).round_ties_even() as usize).max(1)).collect();
    let first = |c: &[usize], v: usize| c.iter().position(|x| *x == v).unwrap_or(0);
    while counts.iter().sum::<usize>() > n {
        let i = first(&counts, *counts.iter().max().unwrap_or(&0));
        counts[i] -= 1;
    }
    while counts.iter().sum::<usize>() < n {
        let i = first(&counts, *counts.iter().min().unwrap_or(&0));
        counts[i] += 1;
    }
    let mut out = vec![];
    for ((run, n), long) in runs.iter().zip(counts).zip(long) {
        for i in 0..n {
            let mut t = (i as f64 + 0.5) / n as f64;
            if loose {
                t = (t + uniform(-0.35, 0.35, true) / n as f64).clamp(0.02, 0.98);
            }
            let mut px = t * long;
            for (k, w) in run.windows(2).enumerate() {
                let d = geo::dist(w[0], w[1]);
                if px <= d || k + 2 == run.len() {
                    out.push(geo::between(w[0], w[1], if d > 0.0 { (px / d).min(1.0) } else { 0.0 }));
                    break;
                }
                px -= d;
            }
        }
    }
    out
}

/// The heroes go in on the two top edges, which the troops leave free: the Queen on one, the King near the top corner,
/// the others on the other one.
pub fn hero_places(heroes: &[&str], loose: bool) -> Vec<P> {
    let (mut one, mut two) = ((EDGES[1].0, EDGES[1].1), (EDGES[2].1, EDGES[2].0));
    if loose && fastrand::bool() {
        (one, two) = (two, one);
    }
    let mut others = 0;
    heroes.iter().map(|h| match *h {
        "hero_queen" => geo::between(one.0, one.1, if loose { uniform(0.55, 0.78, true) } else { 0.66 }),
        "hero_king" => {
            let e = if !loose || fastrand::bool() { one } else { two };
            geo::between(e.0, e.1, if loose { uniform(0.84, 0.95, true) } else { 0.9 })
        }
        _ => {
            let t = 0.62 + 0.09 * others as f64 + uniform(-0.07, 0.07, loose);
            others += 1;
            geo::between(two.0, two.1, t.min(0.95))
        }
    }).collect()
}

/// `px` from a place towards the middle of the map, never past it.
fn inside(p: P, px: f64) -> P {
    let m = geo::f(BASE_MIDDLE);
    let d = geo::dist(p, m).max(1e-9);
    geo::between(p, m, px.min(d * 0.8) / d)
}

/// The middles of `k` groups of the troops that were dropped, biggest first. No group reaches over a wide gap.
fn groups(drops: &[Pt], k: usize) -> Vec<P> {
    let k = k.min(drops.len());
    if k == 0 {
        return vec![];
    }
    let m = geo::f(BASE_MIDDLE);
    let mut p: Vec<P> = drops.iter().map(|p| geo::f(*p)).collect();
    p.sort_by(|a, b| (a.1 - m.1).atan2(a.0 - m.0).total_cmp(&(b.1 - m.1).atan2(b.0 - m.0)));
    let gap = |i: usize| geo::dist(p[i], p[(i + 1) % p.len()]);
    let widest = (0..p.len()).rev().max_by(|a, b| gap(*a).total_cmp(&gap(*b))).unwrap_or(0);
    let cut = (widest + 1) % p.len();
    p.rotate_left(cut);
    let mut runs: Vec<Vec<P>> = vec![];
    for (i, at) in p.iter().enumerate() {
        match runs.last_mut() {
            Some(run) if geo::dist(p[i - 1], *at) <= 300.0 => run.push(*at),
            _ => runs.push(vec![*at]),
        }
    }
    // one more group where a group covers the most troops
    let mut shares = vec![0usize; runs.len()];
    for _ in 0..k {
        let load = |i: &usize| runs[*i].len() as f64 / (shares[*i] + 1) as f64;
        let i = (0..runs.len()).rev().max_by(|a, b| load(a).total_cmp(&load(b))).unwrap_or(0);
        shares[i] += 1;
    }
    let mut out: Vec<(usize, P)> = vec![];
    for (run, n) in runs.iter().zip(shares) {
        for part in (0..n).map(|i| &run[i * run.len() / n..(i + 1) * run.len() / n]).filter(|c| !c.is_empty()) {
            let sum = part.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
            out.push((part.len(), (sum.0 / part.len() as f64, sum.1 / part.len() as f64)));
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.0));
    out.into_iter().map(|g| g.1).collect()
}

/// `n` places for spells, `depth` px inside the groups of troops; more on one group go further in.
pub fn on_troops(drops: &[Pt], n: usize, depth: f64) -> Vec<P> {
    let g = groups(drops, n);
    if g.is_empty() {
        return vec![];
    }
    (0..n).map(|i| inside(g[i % g.len()], depth + 70.0 * (i / g.len()) as f64)).collect()
}
