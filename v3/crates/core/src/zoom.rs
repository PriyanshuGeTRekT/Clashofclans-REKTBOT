//! Zoom. All pictures were taken at one zoom level. Some sceneries zoom out further, so the village is measured by its
//! Town Hall and brought to that level with one spread of the fingers, remembered per scenery.
use crate::{paths, say, Area, Bot, Frame, Pt, Res};
use imgproc::{scale as resized, Img, Interp, Map};
use serde_json::{json, Value};

const TOLERANCE: f64 = 0.08;
const MIN_SCORE: f64 = 0.70;
const SEARCH: Area = (120, 50, 1480, 760);
const PROBE: i32 = 120;

pub struct Zoom {
    townhall: Option<String>,
    /// how large the village is drawn when the usual zoom can't be reached
    world: f64,
    /// the last zoom did not work
    broken: bool,
}

impl Bot {
    /// Did the last zoom fail? A battle that starts zoomed in would be wasted.
    pub fn cant_zoom(&self) -> bool {
        self.zoom.lock().unwrap().broken
    }
}

impl Default for Zoom {
    fn default() -> Self {
        Zoom { townhall: None, world: 1.0, broken: false }
    }
}

fn file() -> std::path::PathBuf {
    paths::data("logs/zoom_calibration.json")
}

fn load() -> Value {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn save(v: &Value) {
    if let Err(e) = paths::write_whole(&file(), v.to_string().as_bytes()) {
        say!("[ZOOM] The zoom level could not be saved: {e}");
    }
}

fn how(s: f64) -> Interp {
    if s < 1.0 { Interp::Area } else { Interp::Linear }
}

fn best(f: &Frame, img: &Img, scales: &[f64]) -> Option<(f64, f64, Pt)> {
    crate::vision::best_in_turn(scales, |&s| {
        let t = resized(img, s, s, how(s));
        if t.h < 8 {
            return None;
        }
        f.best(&t, SEARCH).map(|h| (h.score as f64, s, h.centre()))
    }, |b| b.0 as f32)
}

/// How large the village is drawn (1 = usual) and where the Town Hall is.
pub fn measure(b: &Bot, f: &Frame, home: bool) -> Option<(f64, Pt)> {
    let group = b.vision.group("townhall");
    let known = {
        let mut z = b.zoom.lock().unwrap();
        if z.townhall.is_none() {
            z.townhall = load()["th_template"].as_str().map(String::from);
        }
        z.townhall.clone().filter(|k| group.contains_key(k))
    };
    let coarse: Vec<f64> = (0..19).map(|i| ((0.30 + 0.06 * i as f64) * 100.0).round() / 100.0).collect();
    let mut found: Vec<(f64, f64, &String)> = vec![];
    let names = known.iter().filter_map(|k| group.get_key_value(k)).chain(group.iter().filter(|(k, _)| Some(*k) != known.as_ref()));
    for (name, t) in names {
        if let Some((score, s, _)) = best(f, &t.img, &coarse) {
            found.push((score, s, name));
            // the player's own level is tried first
            if Some(name) == known.as_ref() && score >= MIN_SCORE {
                break;
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (score, s, at, name) = found.iter().take(3).filter_map(|(_, s, name)| {
        let fine: Vec<f64> = [-0.04, -0.02, 0.0, 0.02, 0.04].iter().map(|d| s + d).filter(|s| *s > 0.2).collect();
        best(f, &group[*name].img, &fine).map(|(score, s, at)| (score, s, at, *name))
    }).reduce(|a, b| if b.0 > a.0 { b } else { a })?;
    // a tiny picture matches noise: ask for more the smaller it is
    if score < MIN_SCORE + (0.5 - s).max(0.0) * 0.5 {
        return None;
    }
    if Some(name) != known.as_ref() {
        b.zoom.lock().unwrap().townhall = Some(name.clone());
        if home || s < 0.9 {
            let mut c = load();
            c["th_template"] = json!(name);
            save(&c);
        }
    }
    Some((s, at))
}

/// Zoom out as far as it goes: the second finger moves to the first one in the middle.
pub fn out(b: &Bot) -> Res<bool> {
    reset_world(b);
    out_plain(b)
}

fn out_plain(b: &Bot) -> Res<bool> {
    b.ctl.check()?;
    let ok = b.dev.pinch([(800, 450), (1200, 450)], [(800, 450), (800, 450)], 20);
    b.zoom.lock().unwrap().broken = !ok;
    b.wait(0.35)?;
    Ok(ok)
}

fn spread(b: &Bot, by: f64) -> Res<()> {
    b.ctl.check()?;
    let z = 60 + by as i32;
    b.dev.pinch([(740, 450), (860, 450)], [(800 - z, 450), (800 + z, 450)], 20);
    b.wait(1.5)
}

/// Zoom out in the home village, to the level the pictures were taken at.
pub fn out_home(b: &Bot) -> Res<bool> {
    let ok = out_plain(b)?;
    if ok && std::env::var("CRB_ZOOM_NORMALIZE").as_deref() != Ok("0") {
        normalize(b)?;
    }
    Ok(ok)
}

fn normalize(b: &Bot) -> Res<()> {
    reset_world(b);
    let size = |home: bool| -> Res<Option<f64>> { Ok(measure(b, &b.grab()?, home).map(|m| m.0)) };
    let fits = |s: f64| (s - 1.0).abs() <= TOLERANCE;
    let again = |by: f64| -> Res<Option<f64>> {
        out_plain(b)?;
        b.wait(0.6)?;
        spread(b, by)?;
        size(false)
    };
    let mut probe = false;
    let mut s = size(true)?;
    if s.is_none() {
        // drawn too small to measure, or not the village at all: one spread tells
        spread(b, PROBE as f64)?;
        s = size(true)?;
        if s.is_some_and(fits) {
            return Ok(());
        }
        out_plain(b)?;
        probe = true;
    }
    let Some(s) = s else { return Ok(()) };
    if fits(s) {
        return Ok(());
    }
    if s > 1.0 {
        b.zoom.lock().unwrap().world = s;
        say!("[ZOOM] The village is drawn {s:.2} times as large even fully zoomed out; its pictures are scaled to that");
        return Ok(());
    }
    let mut c = load();
    let key = format!("{}{:.2}", if probe { "probe-" } else { "" }, (s * 20.0).round() / 20.0);
    if let Some(by) = c[&key].as_f64() {
        // the same spread now and then lands a little off
        spread(b, by)?;
        if size(false)?.is_some_and(fits) || again(by)?.is_some_and(fits) {
            return Ok(());
        }
        say!("[ZOOM] The remembered zoom for this scenery is off, finding it again");
    } else {
        say!("[ZOOM] The village is drawn at {s:.2}: this scenery zooms out further, finding the right zoom");
    }
    let (mut lo, mut hi) = (40.0, 320.0);
    let mut found: Option<(f64, f64, f64)> = None;
    let mut last = 0.0;
    for _ in 0..7 {
        let mid = (lo + hi) / 2.0;
        last = mid;
        let Some(got) = again(mid)? else {
            // zoomed in so far that the Town Hall left the screen, or still too small to see
            if probe && mid < PROBE as f64 { lo = mid } else { hi = mid }
            continue;
        };
        let off = (got - 1.0).abs();
        if found.is_none_or(|f| off < f.0) {
            found = Some((off, mid, got));
        }
        if off <= TOLERANCE / 2.0 {
            break;
        }
        if got < 1.0 { lo = mid } else { hi = mid }
    }
    let Some((_, by, mut got)) = found else {
        say!("[ZOOM] No zoom fits this scenery");
        return Ok(());
    };
    if by != last {
        got = again(by)?.unwrap_or(got);
    }
    if fits(got) {
        c[&key] = json!((by * 10.0).round() / 10.0);
        if let Some(t) = &b.zoom.lock().unwrap().townhall {
            c["th_template"] = json!(t);
        }
        save(&c);
        say!("[ZOOM] Scenery {key}: zoom found and saved ({got:.2})");
    } else {
        b.zoom.lock().unwrap().world = got;
        say!("[ZOOM] The closest zoom is {got:.2}");
    }
    Ok(())
}

pub fn world(b: &Bot) -> f64 {
    b.zoom.lock().unwrap().world
}

/// Call it when the view changes (battle, Builder Base).
pub fn reset_world(b: &Bot) {
    b.zoom.lock().unwrap().world = 1.0;
}

/// Scores of a picture of something in the village; scaled as the village is drawn when it is not found as it is.
pub fn match_world(b: &Bot, f: &Frame, tpl: &Img, threshold: f32, area: Area) -> (Map, Img) {
    let m = f.scores(tpl, area);
    let w = world(b);
    let top = |m: &Map| if m.d.is_empty() { -1.0 } else { m.min_max().max };
    if (w - 1.0).abs() > TOLERANCE && top(&m) < threshold {
        let t = resized(tpl, w, w, how(w));
        let m2 = f.scores(&t, area);
        if top(&m2) > top(&m) {
            return (m2, t);
        }
    }
    (m, tpl.clone())
}
