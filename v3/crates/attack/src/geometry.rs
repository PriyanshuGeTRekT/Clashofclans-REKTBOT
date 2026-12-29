//! Where troops can go in: the outer edges of a zoomed-out enemy village, and points along them.
use core3::{Area, Pt};

pub type P = (f64, f64);
/// A line on the screen from one end to the other.
pub type Side = (P, P);

/// Outer deploy edges: bottom left, top left, top right, bottom right.
pub const EDGES: [Side; 4] = [
    ((385.0, 624.0), (160.0, 456.0)),
    ((163.0, 414.0), (690.0, 24.0)),
    ((913.0, 17.0), (1399.0, 381.0)),
    ((1415.0, 466.0), (1112.0, 711.0)),
];

/// The sides an army is dropped on: bottom right, top right, top left. Most of the fourth one lies under buttons.
pub const SIDES: [Side; 3] = [
    ((1123.0, 711.0), (1451.0, 460.0)),
    ((1444.0, 398.0), (949.0, 26.0)),
    ((658.0, 22.0), (167.0, 392.0)),
];

/// The middle of the enemy village.
pub const BASE_MIDDLE: Pt = (800, 430);
/// Middle of the diamond the edges make.
pub const DIAMOND_MIDDLE: P = (779.625, 386.625);

/// Buttons and counters of the battle screen that a tap must never reach.
const BUTTONS: [Area; 7] = [
    (0, 0, 340, 255),       // the attacked player and the loot
    (690, 0, 910, 100),     // the clock
    (1225, 0, 1600, 215),   // own storages
    (0, 600, 235, 720),     // End Battle
    (215, 625, 485, 720),   // Boost Heroes, next to it before the first troop
    (1320, 560, 1600, 720), // damage and stars, Next
    (0, 712, 1600, 900),    // the cards
];
const RIM: i32 = 12;

pub fn f(p: Pt) -> P {
    (p.0 as f64, p.1 as f64)
}

pub fn whole(p: P) -> Pt {
    (p.0 as i32, p.1 as i32)
}

pub fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The place `t` of the way from a to b.
pub fn between(a: P, b: P, t: f64) -> P {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

pub fn middle(s: Side) -> P {
    between(s.0, s.1, 0.5)
}

/// Can this place be tapped without pressing a button?
pub fn is_free(p: Pt) -> bool {
    (RIM..=1600 - RIM).contains(&p.0) && (RIM..=900 - RIM).contains(&p.1)
        && !BUTTONS.iter().any(|a| (a.0..=a.2).contains(&p.0) && (a.1..=a.3).contains(&p.1))
}

/// The nearest free place on the way to the middle of the map. `around`: the taps spread this far, so that is free too.
pub fn free_near(p: Pt, around: i32) -> Pt {
    let mut q = p;
    for _ in 0..8 {
        if [(-around, -around), (around, -around), (-around, around), (around, around)].iter().all(|d| is_free((q.0 + d.0, q.1 + d.1))) {
            break;
        }
        q = whole(towards(f(q), f(BASE_MIDDLE), 40.0));
    }
    q
}

/// `px` further from a to b, but never all the way.
pub fn towards(a: P, b: P, px: f64) -> P {
    let d = dist(a, b).max(1e-9);
    between(a, b, px.min(d * 0.9) / d)
}

/// `px` to the side of a point on the way from a to b.
pub fn beside(p: P, a: P, b: P, px: f64) -> P {
    let d = dist(a, b).max(1e-9);
    (p.0 - (b.1 - a.1) / d * px, p.1 + (b.0 - a.0) / d * px)
}

/// The place on a side nearest to a point, at least `margin` px from both ends.
pub fn nearest(p: Pt, s: Side, margin: f64) -> Pt {
    let (dx, dy) = (s.1.0 - s.0.0, s.1.1 - s.0.1);
    let len = dx.hypot(dy);
    if len == 0.0 {
        return whole(s.0);
    }
    let t = ((p.0 as f64 - s.0.0) * dx + (p.1 as f64 - s.0.1) * dy) / (len * len);
    let m = margin / len;
    whole(between(s.0, s.1, t.min(1.0 - m).max(m)))
}

/// Which of these sides has its middle nearest to the point.
pub fn nearest_side(p: Pt, sides: &[Side]) -> usize {
    let far = |s: &Side| {
        // whole pixels, so that equal bases always give equal sides
        let m = middle(*s);
        dist((m.0.floor(), m.1.floor()), f(p))
    };
    (0..sides.len()).min_by(|&a, &b| far(&sides[a]).total_cmp(&far(&sides[b]))).unwrap_or(0)
}

/// `n` places evenly over `width` px along a side, round `centre`.
pub fn row(s: Side, centre: Pt, width: f64, n: usize) -> Vec<Pt> {
    let len = dist(s.0, s.1);
    if n == 1 || len == 0.0 {
        return vec![centre; n.min(1)];
    }
    let (ux, uy) = ((s.1.0 - s.0.0) / len, (s.1.1 - s.0.1) / len);
    (0..n).map(|i| {
        let off = -width / 2.0 + width / (n - 1) as f64 * i as f64;
        whole((centre.0 as f64 + ux * off, centre.1 as f64 + uy * off))
    }).collect()
}

/// The same without places on buttons; the free ones are used again for what is missing.
pub fn free_row(s: Side, centre: Pt, width: f64, n: usize) -> Vec<Pt> {
    let free = |n| row(s, centre, width, n).into_iter().filter(|p| is_free(*p)).collect::<Vec<_>>();
    let some = free(n);
    let some = if some.is_empty() { free(9) } else { some };
    some.iter().cycle().take(if some.is_empty() { 0 } else { n }).copied().collect()
}

/// A side moved `px` away from the village.
pub fn further_out(s: Side, px: f64) -> Side {
    let len = dist(s.0, s.1).max(1.0);
    let (mut nx, mut ny) = (-(s.1.1 - s.0.1) / len, (s.1.0 - s.0.0) / len);
    let m = middle(s);
    if dist((m.0 + nx, m.1 + ny), f(BASE_MIDDLE)) < dist(m, f(BASE_MIDDLE)) {
        (nx, ny) = (-nx, -ny);
    }
    ((s.0.0 + nx * px, s.0.1 + ny * px), (s.1.0 + nx * px, s.1.1 + ny * px))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diamond_has_its_middle() {
        let n: (f64, f64) = EDGES.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0.0 + s.1.0, a.1 + s.0.1 + s.1.1));
        assert_eq!((n.0 / 8.0, n.1 / 8.0), DIAMOND_MIDDLE);
    }

    #[test]
    fn rows_stay_off_the_buttons() {
        for s in SIDES {
            for n in [1, 2, 9, 40] {
                let r = free_row(s, nearest(BASE_MIDDLE, s, 160.0), 320.0, n);
                assert_eq!(r.len(), n);
                assert!(r.iter().all(|p| is_free(*p)));
            }
        }
        assert!(row(SIDES[0], (900, 500), 300.0, 0).is_empty());
        assert_eq!(row(SIDES[0], (900, 500), 300.0, 1), [(900, 500)]);
    }

    #[test]
    fn a_point_on_a_button_moves_into_the_village() {
        assert_eq!(free_near((700, 300), 50), (700, 300));
        let p = free_near((760, 760), 50);
        assert!(is_free((p.0, p.1 + 50)) && p.1 < 700);
    }

    #[test]
    fn further_out_is_further_from_the_village() {
        for s in SIDES {
            let out = further_out(s, 30.0);
            assert!((dist(middle(out), middle(s)) - 30.0).abs() < 1e-9);
            assert!(dist(middle(out), f(BASE_MIDDLE)) > dist(middle(s), f(BASE_MIDDLE)));
        }
    }
}
