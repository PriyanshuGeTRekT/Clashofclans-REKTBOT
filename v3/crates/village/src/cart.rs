//! Collecting on the Builder Base: the bubbles over the collectors and the Elixir Cart at the top edge of the map, which
//! gets a reward for every attack.
use crate::builder::{put_camera, status};
use crate::reading::share;
use core3::{say, zoom, Area, Bot, Frame, Pt, Res};
use imgproc::hsv;

/// Counters and buttons of the game: no bubble is looked for there.
const HUD: [Area; 6] = [(0, 0, 360, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 700, 340, 900), (340, 780, 820, 900), (1270, 380, 1600, 900)];
/// The cart after the camera was put in its place.
const CART: Pt = (1007, 157);
const COLLECT: Area = (1078, 722, 1276, 796);
const CLOSE: Pt = (1340, 88);

fn bubble(b: &Bot, f: &Frame, key: &str, allowed: impl Fn(Pt) -> bool) -> Option<Pt> {
    let group = b.vision.group("collect");
    let (map, t) = zoom::match_world(b, f, &group.get(key)?.img, 0.78, f.whole());
    map.places(0.78).into_iter().map(|(x, y, s)| ((x + t.w as i32 / 2, y + t.h as i32 / 2), s))
        .filter(|(p, _)| !HUD.iter().any(|a| p.0 >= a.0 && p.0 < a.2 && p.1 >= a.1 && p.1 < a.3) && allowed(*p))
        .max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// The title is text; the picture of the cart in the window has none and also shows in other languages.
fn is_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "bb_cart_title", 0.8, (560, 50, 1040, 140)).is_some() || b.vision.find(f, "bb_cart_art", 0.75, (250, 560, 640, 880)).is_some()
}

fn wait_open(b: &Bot, seconds: f64) -> Res<bool> {
    let open = b.wait_until(seconds, 0.5, |b, f| Ok(is_open(b, f).then_some(())))?.is_some();
    if open {
        b.wait(0.4)?; // let it finish drawing before Collect is read
    }
    Ok(open)
}

/// A collector whose storage is full is selected by the tap: let go of it, and close a window that opened.
fn deselect(b: &Bot) -> Res<()> {
    b.tap_away()?;
    b.wait(0.5)?;
    if let Some(at) = b.find("upgrade_window_close", 0.8, (1100, 0, 1600, 200))? {
        b.tap(at)?;
        b.wait(0.8)?;
    }
    Ok(())
}

/// The cart was opened by its bubble a moment ago.
#[derive(Default)]
struct Handled(f64);

/// One tap per kind collects all collectors of that kind.
pub(crate) fn collect(b: &Bot) -> Res<()> {
    let mut taps = 0;
    for key in ["collect_bubble_bb_gold", "collect_bubble_bb_elixir"] {
        let Some(at) = bubble(b, &b.grab()?, key, |_| true) else { continue };
        b.tap(at)?;
        taps += 1;
        b.wait(0.8)?;
        // a full cart has the same bubble as an elixir collector
        if wait_open(b, 2.0)? {
            say!("[COLLECT] That bubble was the Elixir Cart");
            empty(b)?;
            let now = b.now();
            b.kept_own::<Handled, _>(|h| h.0 = now);
        } else {
            deselect(b)?;
        }
    }
    if taps > 0 {
        say!("[COLLECT] Builder Base: collected {taps} resource type(s)");
    }
    Ok(())
}

pub(crate) fn collect_cart(b: &Bot) -> Res<()> {
    let now = b.now();
    if b.kept_own::<Handled, _>(|h| now - h.0 < 30.0) {
        return Ok(());
    }
    status(b, "Collecting Elixir Cart");
    // the first tap can land while a collector is selected or the map still glides
    for _ in 0..2 {
        put_camera(b)?;
        b.wait(0.6)?;
        let f = b.grab()?;
        // its own bubble is the surest: the cart looks different in other sceneries. While the base is attacked the
        // bubble shows two axes instead of the drop
        let near = |p: Pt| (p.0 - CART.0).abs() < 350 && (p.1 - CART.1).abs() < 260;
        let at = ["collect_bubble_bb_elixir", "collect_bubble_bb_axes"].iter().find_map(|k| bubble(b, &f, k, near))
            .or_else(|| b.vision.find(&f, "bb_elixir_cart", 0.75, (400, 0, 1230, 450))).unwrap_or(CART);
        b.tap(at)?;
        b.wait(1.0)?;
        if wait_open(b, 5.0)? {
            return empty(b);
        }
        b.save_picture(&b.grab()?, "bb_cart");
        deselect(b)?;
        b.wait(0.5)?;
    }
    say!("[COLLECT] The Elixir Cart did not open");
    Ok(())
}

/// The window is open: collect when the button is green, then close it.
fn empty(b: &Bot) -> Res<()> {
    let green = share(&hsv(&b.grab()?.crop(COLLECT)), |p| (35..=85).contains(&p[0]) && p[1] > 110) > 0.35;
    if green {
        b.tap(((COLLECT.0 + COLLECT.2) / 2, (COLLECT.1 + COLLECT.3) / 2))?;
        b.wait(1.5)?;
        say!("[COLLECT] Builder Base Elixir Cart collected");
        let now = b.now();
        b.stat(|s| s.builder.cart_at = Some(now));
    } else {
        say!("[COLLECT] Builder Base Elixir Cart is empty");
    }
    if is_open(b, &b.grab()?) {
        b.tap(CLOSE)?;
        b.wait(1.0)?;
    }
    Ok(())
}
