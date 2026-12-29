//! Collect resources: the bubbles over full collectors, the gem box, the loot cart, and the same on the Builder Base.
//! One tap on a bubble collects every collector of that kind.
use crate::look::{close_cross, deselect, peaks, share, without, HUD};
use core3::{say, zoom, Area, Bot, Frame, Pt, Res};
use imgproc::hsv;

const EVERY: f64 = 600.0;
const BUBBLES: [&str; 4] = ["gold", "elixir", "dark", "gem"];
const CROSS: Area = (1100, 0, 1600, 200);

pub fn due(b: &Bot) -> bool {
    b.cfg().on("COLLECT_RESOURCES") && b.due("collect")
}

/// The village without the game's own buttons, for `spots`.
pub fn village(f: &Frame) -> Frame {
    without(f, &HUD)
}

/// Places of a coloured picture in the village, best first.
pub fn spots(b: &Bot, village: &Frame, key: &str, threshold: f32) -> Vec<Pt> {
    let group = b.vision.group("collect");
    let Some(t) = group.get(key) else { return vec![] };
    let (map, tpl) = zoom::match_world(b, village, &t.img, threshold, village.whole());
    peaks(&map, &tpl, threshold, (tpl.w as i32, tpl.h as i32)).into_iter().take(20).map(|p| p.1).collect()
}

fn bubbles(b: &Bot, village: &Frame, kind: &str) -> Vec<Pt> {
    spots(b, village, &format!("collect_bubble_{kind}"), 0.78)
}

/// A tap on a collector whose storage is full selects the building: let go of it, so the next tap can't land on its
/// buttons, and close what may have opened.
fn let_go(b: &Bot) -> Res<Frame> {
    deselect(b, 0.5)?;
    close_cross(b, CROSS, 2)
}

pub fn run(b: &Bot) -> Res<()> {
    b.later("collect", EVERY);
    let mut screen = village(&b.grab()?);
    for kind in BUBBLES {
        let before = bubbles(b, &screen, kind);
        let Some(&at) = before.first() else { continue };
        b.tap(at)?;
        b.wait(0.8)?;
        screen = village(&let_go(b)?);
        // bubbles that stay after the tap: that storage is full
        match before.len().saturating_sub(bubbles(b, &screen, kind).len()) {
            0 => say!("[COLLECT] {kind}: storage full, not collected"),
            n => say!("[COLLECT] {kind}: collected from {n} collector(s)"),
        }
    }
    if b.cfg().on("COLLECT_LOOT_CART") {
        if let Some(&(x, y)) = spots(b, &screen, "collect_label", 0.75).first() {
            loot_cart(b, (x, y + 40))?;
        }
    }
    Ok(())
}

fn loot_cart(b: &Bot, at: Pt) -> Res<()> {
    b.tap(at)?;
    b.wait(1.5)?;
    let f = b.grab()?;
    if let Some(button) = b.vision.find(&f, "collect_cart_button", 0.8, (500, 500, 1100, 800)) {
        b.tap(button)?;
        say!("[COLLECT] Loot cart collected");
    } else {
        say!("[COLLECT] Loot cart window not recognised");
        b.save_picture(&f, "loot_cart");
    }
    b.wait(1.0)?;
    close_cross(b, CROSS, 2)?;
    let_go(b)?;
    Ok(())
}

// ---- Builder Base ----

const CART: Pt = (1007, 157);
const CART_BUTTON: Area = (1078, 722, 1276, 796);
const CART_CLOSE: Pt = (1340, 88);
const CART_HUD: [Area; 6] = [(0, 0, 400, 320), (1230, 0, 1600, 330), (0, 380, 160, 660), (0, 650, 340, 900), (340, 780, 820, 900), (1270, 380, 1600, 900)];
/// These drags always bring the map to the same place.
const TO_CORNER: [(i32, i32, i32, i32, i32); 5] =
    [(1100, 650, 400, 200, 350), (1100, 650, 400, 200, 350), (1100, 650, 400, 200, 350), (1100, 650, 400, 200, 350), (800, 250, 800, 500, 350)];

/// The Elixir Cart was dealt with a moment ago: when, and was there something in it.
#[derive(Default)]
struct CartSeen(f64, bool);

/// Collect on the Builder Base, which has to be on the screen. How many kinds were tapped.
pub fn builder_base(b: &Bot) -> Res<usize> {
    let mut screen = village(&b.grab()?);
    let mut taps = 0;
    for kind in ["bb_gold", "bb_elixir"] {
        let Some(&at) = bubbles(b, &screen, kind).first() else { continue };
        b.tap(at)?;
        taps += 1;
        b.wait(0.8)?;
        // a full Elixir Cart carries the same bubble as a collector: its window must not be closed before it is collected
        let now = if let Some(window) = wait_for_cart(b, 2.0)? {
            say!("[COLLECT] That bubble was the Elixir Cart");
            empty_cart(b, &window)?;
            b.grab()?
        } else {
            let_go(b)?
        };
        screen = village(&now);
    }
    if taps > 0 {
        say!("[COLLECT] Builder Base: collected {taps} resource type(s)");
    }
    Ok(taps)
}

/// The cart picture in the window has no text, so it is also found in another language and while the window still opens.
pub fn cart_open(b: &Bot, f: &Frame) -> bool {
    b.vision.find(f, "bb_cart_title", 0.8, (560, 50, 1040, 140)).is_some() || b.vision.find(f, "bb_cart_art", 0.75, (250, 560, 640, 880)).is_some()
}

fn wait_for_cart(b: &Bot, seconds: f64) -> Res<Option<Frame>> {
    if b.wait_until(seconds, 0.5, |b, f| Ok(cart_open(b, f).then_some(())))?.is_none() {
        return Ok(None);
    }
    b.wait(0.4)?; // let the window finish drawing
    b.grab().map(Some)
}

/// Where the cart stands: under its bubble (a drop, or crossed axes while the base is attacked), else by its looks.
fn find_cart(b: &Bot, f: &Frame) -> Pt {
    let screen = village(f);
    let bubble = ["bb_elixir", "bb_axes"].iter().find_map(|k| {
        bubbles(b, &screen, k).into_iter().find(|p| (p.0 - CART.0).abs() < 350 && (p.1 - CART.1).abs() < 260)
    });
    bubble.or_else(|| cart_by_looks(b, f)).unwrap_or(CART)
}

pub fn cart_by_looks(b: &Bot, f: &Frame) -> Option<Pt> {
    let t = b.vision.get("bb_elixir_cart")?;
    let mut m = f.scores(&t.img, f.whole());
    let (w, h) = (t.img.w as i32 / 2, t.img.h as i32 / 2);
    for a in CART_HUD {
        m.blank((a.0 - w, a.1 - h), (a.2 - w - 1, a.3 - h - 1), -1.0);
    }
    peaks(&m, &t.img, 0.75, (20, 20)).first().map(|p| p.1)
}

/// Open the Elixir Cart of the Builder Base and collect it. True when something was in it.
pub fn elixir_cart(b: &Bot) -> Res<bool> {
    let now = b.now();
    if let Some(had) = b.kept_own(|c: &mut CartSeen| (now - c.0 < 30.0).then_some(c.1)) {
        return Ok(had);
    }
    // the first tap can go to a collector that is still selected, or come while the map glides: try twice
    for attempt in 0..2 {
        zoom::out(b)?;
        b.wait(0.5)?;
        for s in TO_CORNER {
            b.swipe(s)?;
            b.wait(0.5)?;
        }
        b.wait(0.6)?;
        b.tap(find_cart(b, &b.grab()?))?;
        b.wait(1.0)?;
        if let Some(window) = wait_for_cart(b, 5.0)? {
            return empty_cart(b, &window);
        }
        if attempt == 1 {
            say!("[COLLECT] Builder Base Elixir Cart did not open");
            b.save_picture(&b.grab()?, "bb_cart");
        }
        let_go(b)?;
        b.wait(0.5)?;
    }
    Ok(false)
}

/// Is the Collect button of the cart window green?
pub fn cart_full(f: &Frame) -> bool {
    share(&hsv(&f.crop(CART_BUTTON)), |p| (35..=85).contains(&p[0]) && p[1] > 110) > 0.35
}

fn empty_cart(b: &Bot, window: &Frame) -> Res<bool> {
    let green = cart_full(window);
    if green {
        b.tap(((CART_BUTTON.0 + CART_BUTTON.2) / 2, (CART_BUTTON.1 + CART_BUTTON.3) / 2))?;
        b.wait(1.5)?;
        say!("[COLLECT] Builder Base Elixir Cart collected");
    } else {
        say!("[COLLECT] Builder Base Elixir Cart is empty");
    }
    if cart_open(b, &b.grab()?) {
        b.tap(CART_CLOSE)?;
        b.wait(1.0)?;
    }
    let now = b.now();
    b.kept_own(|c: &mut CartSeen| *c = CartSeen(now, green));
    Ok(green)
}
