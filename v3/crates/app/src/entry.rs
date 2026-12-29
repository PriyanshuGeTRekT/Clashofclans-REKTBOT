//! "Shortest real path": the side whose deploy line comes closest to the Town Hall, instead of the side whose middle does.
use attack::geometry::{dist, f as exact, middle, nearest_side, SIDES};
use attack::redline;
use core3::{say, Bot, Frame, Pt};

/// The outer edge that is the same as each side an army is dropped on.
const EDGE_OF: [usize; 3] = [3, 2, 1];
const NAMES: [&str; 3] = ["bottom right", "top right", "top left"];
/// No real deploy line is this close to a Town Hall.
const TOO_CLOSE: f64 = 140.0;
/// Another side has to be this much shorter.
const WORTH_IT: f64 = 40.0;

/// A point that makes the strategy choose that side; None when the line was not read.
pub fn point(_: &Bot, f: &Frame, townhall: Pt) -> Option<Pt> {
    let line = redline::detect(&f.img)?;
    let far = EDGE_OF.map(|e| (0..=24).map(|i| dist(line.at(e, i as f64 / 24.0), exact(townhall))).fold(f64::MAX, f64::min));
    let seen = (0..3).map(|i| format!("{} {:.0} px", NAMES[i], far[i])).collect::<Vec<_>>().join(", ");
    let side = choose(far, nearest_side(townhall, &SIDES));
    let Some(side) = side else {
        say!("[SMART] Entry side: the red line was not read reliably ({seen}); using the nearest edge");
        return None;
    };
    say!("[SMART] Entry side: {} ({seen})", NAMES[side]);
    let m = middle(SIDES[side]);
    Some((m.0 as i32, m.1 as i32))
}

fn choose(far: [f64; 3], usual: usize) -> Option<usize> {
    let best = (0..3).min_by(|a, b| far[*a].total_cmp(&far[*b]))?;
    if far[best] < TOO_CLOSE {
        return None;
    }
    Some(if far[usual] - far[best] < WORTH_IT { usual } else { best })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_side_only_when_clearly_shorter() {
        assert_eq!(choose([300.0, 200.0, 400.0], 0), Some(1));
        assert_eq!(choose([230.0, 200.0, 400.0], 0), Some(0));
        assert_eq!(choose([300.0, 24.0, 400.0], 0), None);
    }
}
