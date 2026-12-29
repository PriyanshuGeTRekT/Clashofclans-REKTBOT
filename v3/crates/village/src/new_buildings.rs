//! Buildings the village does not have yet. The Build menu lists them with the word "New". A tap on such a row closes the
//! menu and shows the building on a free spot, with a red X and a green tick next to each other. Only that pair is ever
//! answered, no other window is confirmed: nothing is bought with gems.
use crate::menu::{self, Card, Tab};
use crate::reading::share;
use core3::{say, Area, Bot, Frame, Img, Pt, Res};
use imgproc::{bounding_rect, contour_area, convex_hull, find_contours, hsv, in_range, open as remove_specks};

pub use crate::menu::is_new;

const AREA: Area = (160, 60, 1420, 780);
const MOST_WALLS: usize = 10; // after a wall the game offers the next one at once
const PAGES: usize = 16;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pair {
    /// None when the spot is not free (the tick is grey)
    pub tick: Option<Pt>,
    pub cross: Pt,
}

type Range = ([i32; 3], [i32; 3]);

/// Solid, about square buttons of one colour with a white sign: (middle, width, height).
fn buttons(h: &Img, ranges: &[Range]) -> Vec<(Pt, i32, i32)> {
    let Some(mask) = ranges.iter().map(|(lo, hi)| in_range(h, lo, hi)).reduce(|a, b| a.or(&b)) else { return vec![] };
    let mask = remove_specks(&mask, 5, 5);
    find_contours(&mask, false).iter().filter_map(|c| {
        let r = bounding_rect(c);
        let (w, ht) = (r.w as f64, r.h as f64);
        if !((34..=130).contains(&r.w) && (34..=130).contains(&r.h) && (0.7..=1.45).contains(&(w / ht))) {
            return None;
        }
        // its own colour has to fill it: the grass around a button leaves a hole of the same size
        if contour_area(&convex_hull(c)) < 0.7 * w * ht || mask.crop_rect(r).fill_ratio() < 0.4 {
            return None;
        }
        let inside = h.crop((r.x + r.w / 5, r.y + r.h / 5, r.x + r.w - r.w / 5, r.y + r.h - r.h / 5));
        (0.08..=0.7).contains(&share(&inside, |p| p[1] < 60 && p[2] > 200))
            .then_some(((AREA.0 + r.x + r.w / 2, AREA.1 + r.y + r.h / 2), r.w, r.h))
    }).collect()
}

/// The tick and the X of a building that waits to be placed.
pub fn find_pair(f: &Frame) -> Option<Pair> {
    let h = hsv(&f.crop(AREA));
    let red = buttons(&h, &[([0, 130, 140], [9, 255, 255]), ([170, 130, 140], [180, 255, 255])]);
    if red.is_empty() {
        return None;
    }
    // grass is darker than the tick
    [([33, 95, 165], [85, 255, 255]), ([0, 0, 90], [180, 40, 185])].iter().enumerate().find_map(|(i, colour)| {
        let others = buttons(&h, &[*colour]);
        red.iter().find_map(|&(cross, rw, rh)| {
            let (w, h) = (rw as f64, rh as f64);
            others.iter().find(|(at, ow, oh)| {
                let apart = (at.0 - cross.0).abs() as f64;
                (at.1 - cross.1).abs() as f64 <= 0.3 * h && (0.75..=1.35).contains(&(*ow as f64 / w))
                    && (0.75..=1.35).contains(&(*oh as f64 / h)) && (0.9 * w..=4.5 * w).contains(&apart)
            }).map(|(at, ..)| Pair { tick: (i == 0).then_some(*at), cross })
        })
    })
}

/// Answer what the game offers after the tap on the row. True when something was placed.
fn answer(b: &Bot) -> Res<bool> {
    let Some(mut pair) = b.wait_until(4.0, 0.5, |_, f| Ok(find_pair(f)))? else {
        say!("[BUILD] The building did not show with a tick and an X");
        b.save_picture(&b.grab()?, "new_building_no_tick");
        return Ok(false);
    };
    for placed in 0.. {
        let Some(tick) = pair.tick.filter(|_| placed < MOST_WALLS) else {
            if placed == 0 {
                say!("[BUILD] No free spot for it");
                b.save_picture(&b.grab()?, "new_building_no_spot");
            }
            b.tap(pair.cross)?;
            b.wait(0.8)?;
            return Ok(placed > 0);
        };
        b.tap(tick)?;
        b.wait(1.5)?;
        let f = b.grab()?;
        let Some(next) = find_pair(&f) else { return Ok(true) };
        if next.tick.is_some_and(|t| (t.0 - tick.0).abs() < 8 && (t.1 - tick.1).abs() < 8) {
            say!("[BUILD] The tick changed nothing");
            b.save_picture(&f, "new_building_stuck");
            b.tap(next.cross)?;
            b.wait(0.8)?;
            return Ok(placed > 0);
        }
        pair = next;
    }
    Ok(true)
}

/// Place up to `most` new buildings. Gives how many were placed.
pub(crate) fn place(b: &Bot, tab: Tab, most: i64) -> Res<i64> {
    let mut done = 0;
    while done < most {
        let Some((f, card)) = next_row(b, tab)? else { break };
        let look = card.look(&f);
        b.tap(((menu::LIST.0 + menu::LIST.2) / 2, (card.top + card.bottom.min(card.top + 90)) / 2))?;
        if !answer(b)? {
            // one try per building, whatever comes of it
            b.kept_own::<Refused, _>(|r| r.0.push(look));
            b.tap_away()?;
            b.wait(0.6)?;
            menu::close(b)?;
            continue;
        }
        done += 1;
        let free = b.vision.builders_free(&b.grab()?);
        say!("[BUILD] New building placed (free builders now: {})", free.map_or("?".into(), |n| n.to_string()));
        if free.is_none_or(|n| n == 0) {
            break;
        }
    }
    menu::close(b)?;
    Ok(done)
}

#[derive(Default)]
struct Refused(Vec<Img>);

/// The first new building that can be paid.
fn next_row(b: &Bot, tab: Tab) -> Res<Option<(Frame, Card)>> {
    let Some(mut f) = menu::open(b, tab)? else { return Ok(None) };
    for _ in 0..PAGES {
        let row = menu::cards(&f).into_iter().find(|c| {
            is_new(&f, *c) && c.affordable(&f) && {
                let look = c.look(&f);
                !b.kept_own::<Refused, _>(|r| r.0.contains(&look))
            }
        });
        if let Some(c) = row {
            return Ok(Some((f, c)));
        }
        let (next, moved) = menu::scroll(b, &f)?;
        if !moved {
            break;
        }
        f = next;
    }
    Ok(None)
}
