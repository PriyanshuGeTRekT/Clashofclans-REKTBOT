//! Finding buttons and reading numbers. Everything works on a `Frame`, so one screenshot can answer many questions.
use crate::{paths, points as p, Area, Pt};
use imgproc::*;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// A screenshot. What was worked out about it once is kept: grey picture, sums and spectrum per area.
#[derive(Default)]
pub struct Frame {
    pub img: Img,
    grey: OnceLock<Img>,
    fields: Mutex<HashMap<(Area, bool), Arc<Field>>>,
}

impl std::ops::Deref for Frame {
    type Target = Img;
    fn deref(&self) -> &Img {
        &self.img
    }
}

impl Frame {
    pub fn new(img: Img) -> Frame {
        Frame { img, ..Default::default() }
    }

    pub fn grey(&self) -> &Img {
        self.grey.get_or_init(|| if self.img.c == 1 { self.img.clone() } else { gray(&self.img) })
    }

    pub fn whole(&self) -> Area {
        (0, 0, self.img.w as i32, self.img.h as i32)
    }

    fn clamp(&self, a: Area) -> Area {
        let (w, h) = (self.img.w as i32, self.img.h as i32);
        (a.0.clamp(0, w), a.1.clamp(0, h), a.2.clamp(0, w), a.3.clamp(0, h))
    }

    pub fn field(&self, area: Area, colour: bool) -> Arc<Field> {
        let area = self.clamp(area);
        if let Some(f) = self.fields.lock().unwrap().get(&(area, colour)) {
            return f.clone();
        }
        let f = Arc::new(Field::new(&if colour { self.img.crop(area) } else { self.grey().crop(area) }));
        self.fields.lock().unwrap().insert((area, colour), f.clone());
        f
    }

    /// Scores of a picture in an area; grey pictures are compared in grey, colour pictures in colour.
    pub fn scores(&self, tpl: &Img, area: Area) -> Map {
        self.field(area, tpl.c == 3).scores(tpl)
    }

    /// The best place of a picture in an area, whatever its score. None when it does not fit in there.
    pub fn best(&self, tpl: &Img, area: Area) -> Option<Hit> {
        let area = self.clamp(area);
        let m = self.scores(tpl, area);
        (!m.d.is_empty()).then(|| {
            let b = m.min_max();
            Hit { score: b.max, x: area.0 + b.max_at.0, y: area.1 + b.max_at.1, w: tpl.w as i32, h: tpl.h as i32 }
        })
    }

    /// The score of a picture at one place, None when it is not inside the area there.
    fn at(&self, tpl: &Img, (x, y): (i32, i32), area: Area) -> Option<Hit> {
        let (area, w, h) = (self.clamp(area), tpl.w as i32, tpl.h as i32);
        if x < area.0 || y < area.1 || x + w > area.2 || y + h > area.3 {
            return None;
        }
        let img = if tpl.c == 3 { self.img.crop((x, y, x + w, y + h)) } else { self.grey().crop((x, y, x + w, y + h)) };
        Field::new(&img).scores(tpl).d.first().map(|&score| Hit { score, x, y, w, h })
    }

    /// Every place with at least this score, best first, none closer than (dx, dy) to a better one.
    pub fn all(&self, tpl: &Img, area: Area, threshold: f32, dx: i32, dy: i32) -> Vec<Hit> {
        let area = self.clamp(area);
        let mut hits = self.scores(tpl, area).places(threshold);
        hits.sort_by(|a, b| b.2.total_cmp(&a.2));
        let mut out: Vec<Hit> = vec![];
        for (x, y, score) in hits {
            let h = Hit { score, x: area.0 + x, y: area.1 + y, w: tpl.w as i32, h: tpl.h as i32 };
            if !out.iter().any(|o| (o.x - h.x).abs() < dx && (o.y - h.y).abs() < dy) {
                out.push(h);
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub score: f32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Hit {
    pub fn centre(&self) -> Pt {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn area(&self) -> Area {
        (self.x, self.y, self.x + self.w, self.y + self.h)
    }
}

/// A saved picture to look for.
#[derive(Clone, Debug)]
pub struct Tpl {
    pub name: String,
    pub img: Img,
}

impl Tpl {
    pub fn load(path: &Path, colour: bool) -> Option<Tpl> {
        let img = Img::load(path)?;
        let img = match (colour, img.c) {
            (false, 3) => gray(&img),
            (true, 1) => gray_to_bgr(&img),
            _ => img,
        };
        Some(Tpl { name: path.file_stem()?.to_string_lossy().to_lowercase(), img })
    }
}

pub type Group = BTreeMap<String, Tpl>;

/// Buttons that are always there in the home village. Two of them, not darkened, mean "home".
pub const HOME_MARKERS: [(&str, Area); 3] = [
    ("attack_button", (10, 703, 197, 888)),
    ("build_button", (1400, 700, 1600, 900)),
    ("shop_button_home", (1420, 360, 1600, 540)),
];

/// (window, its button, does the game have to load again)
pub const ERROR_POPUPS: [(&str, &str, bool); 5] = [
    ("error_rating", "error_rating_button", false),
    ("error_client", "error_client_button", true),
    ("error_connection", "error_connection_button", true),
    ("error_device", "error_device_button", true),
    ("error_inactivity", "error_inactivity_button", true),
];

pub const WHITE: ([i32; 3], [i32; 3]) = ([0, 0, 200], [180, 60, 255]);
const YELLOW: ([i32; 3], [i32; 3]) = ([26, 120, 200], [36, 255, 255]);
const TH_MIN: f32 = 0.65;
const TH_SURE: f32 = 0.75;

/// What the button below the result of a battle does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndButton {
    Home,
    Chest,
    /// a card, or whatever else the game gives away
    Card,
}

pub struct Vision {
    /// grey pictures by file name; replaced one by one when the bot learns a new look
    templates: RwLock<HashMap<String, Arc<Tpl>>>,
    groups: Mutex<HashMap<String, Arc<Group>>>,
    digits_ui: Vec<(char, Img)>,
    digits_battle: Vec<(char, Img)>,
    /// where each picture was last seen, almost pixel for pixel
    seen: Mutex<HashMap<String, (i32, i32)>>,
}

fn folder(dir: &Path, deep: bool, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for e in entries {
        if e.is_dir() {
            if deep {
                folder(&e, true, out);
            }
        } else if e.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
            out.push(e);
        }
    }
}

/// A score this high is the picture itself.
const SAME: f32 = 0.98;

/// The searches share a few threads. More of them hardly saves time, but costs twice the power: they wait for each other.
fn few_threads() {
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let _ = rayon::ThreadPoolBuilder::new().num_threads((cores / 2).clamp(1, 4)).build_global(); // set already: fine
    }
}

fn digits(dir: &str, smallest: usize) -> Vec<(char, Img)> {
    let mut files = vec![];
    folder(&paths::app("templates/digits").join(dir), false, &mut files);
    files.iter().filter_map(|f| {
        let t = Tpl::load(f, false)?;
        // the first letter of the file name is the digit
        (t.img.h >= smallest).then(|| (t.name.chars().next().unwrap_or('?'), resize(&threshold(&t.img, 180, 255, 0), 30, 40, Interp::Linear)))
    }).collect()
}

impl Default for Vision {
    fn default() -> Self {
        Self::new()
    }
}

impl Vision {
    pub fn new() -> Vision {
        few_threads();
        let root = paths::app("templates");
        let mut files = vec![];
        folder(&root, true, &mut files);
        let own = ["digits", "tabs", "townhall", "walls", "cc_requests"];
        files.retain(|f| {
            let part = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().to_string();
            !own.iter().any(|o| part.contains(o))
        });
        let all = files.par_iter().filter_map(|f| {
            let t = Tpl::load(f, false);
            if t.is_none() {
                crate::say!("[VISION] Could not read {}", f.display());
            }
            t.map(|t| (t.name.clone(), Arc::new(t)))
        }).collect();
        Vision { templates: RwLock::new(all), groups: Default::default(), digits_ui: digits("ui", 35), digits_battle: digits("battle", 0), seen: Default::default() }
    }

    pub fn get(&self, key: &str) -> Option<Arc<Tpl>> {
        self.templates.read().unwrap().get(key).cloned()
    }

    pub fn has(&self, key: &str) -> bool {
        self.templates.read().unwrap().contains_key(key)
    }

    pub fn learn(&self, key: &str, img: Img) {
        self.templates.write().unwrap().insert(key.into(), Arc::new(Tpl { name: key.into(), img }));
    }

    /// The colour pictures of a folder in templates, for example "townhall".
    pub fn group(&self, dir: &str) -> Arc<Group> {
        if let Some(g) = self.groups.lock().unwrap().get(dir) {
            return g.clone();
        }
        let mut files = vec![];
        folder(&paths::app("templates").join(dir), false, &mut files);
        let g: Arc<Group> = Arc::new(files.par_iter().filter_map(|f| Tpl::load(f, true)).map(|t| (t.name.clone(), t)).collect());
        self.groups.lock().unwrap().insert(dir.into(), g.clone());
        g
    }

    /// Best place of a picture, whatever its score.
    pub fn best(&self, f: &Frame, key: &str, area: impl Into<Option<Area>>) -> Option<Hit> {
        let t = self.get(key).or_else(|| {
            // the clan's request buttons are kept apart, in colour
            self.group("cc_requests").get(key).map(|t| Arc::new(Tpl { name: t.name.clone(), img: gray(&t.img) }))
        })?;
        let area = area.into().unwrap_or(f.whole());
        // Most buttons stay where they are: look there first, which costs next to nothing.
        let last = self.seen.lock().unwrap().get(key).copied();
        if let Some(h) = last.and_then(|at| f.at(&t.img, at, area)).filter(|h| h.score >= SAME) {
            return Some(h);
        }
        let hit = f.best(&t.img, area);
        if let Some(h) = hit.filter(|h| h.score >= SAME) {
            self.seen.lock().unwrap().insert(key.into(), (h.x, h.y));
        }
        hit
    }

    /// Where a picture is, None below the threshold.
    pub fn find(&self, f: &Frame, key: &str, threshold: f32, area: impl Into<Option<Area>>) -> Option<Pt> {
        self.best(f, key, area).filter(|h| h.score >= threshold).map(|h| h.centre())
    }

    pub fn any(&self, f: &Frame, keys: &[&str], threshold: f32, area: Area) -> bool {
        keys.iter().any(|k| self.find(f, k, threshold, area).is_some())
    }

    /// Best place over several sizes of the picture.
    pub fn best_scaled(&self, f: &Frame, key: &str, area: Area, scales: &[f64], how: Interp) -> Option<Hit> {
        let t = self.get(key)?;
        best_in_turn(scales, |&s| {
            let (w, h) = (((t.img.w as f64 * s) as usize).max(1), ((t.img.h as f64 * s) as usize).max(1));
            f.best(&resize(&t.img, w, h, how), area)
        }, |h| h.score)
    }

    pub fn find_scaled(&self, f: &Frame, key: &str, area: Area, threshold: f32, scales: &[f64]) -> Option<Pt> {
        self.best_scaled(f, key, area, scales, Interp::Area).filter(|h| h.score >= threshold).map(|h| h.centre())
    }

    /// Every place of a picture, top to bottom.
    pub fn find_all(&self, f: &Frame, key: &str, threshold: f32) -> Vec<Hit> {
        let Some(t) = self.get(key) else { return vec![] };
        let mut v = f.all(&t.img, f.whole(), threshold, (t.img.w as f32 * 0.6).ceil() as i32, (t.img.h as f32 * 0.6).ceil() as i32);
        v.sort_by_key(|h| (h.y, h.x));
        v
    }

    /// The best of a group of colour pictures in an area.
    pub fn best_of<'a>(&self, f: &Frame, group: impl IntoIterator<Item = &'a Tpl>, area: Area) -> Option<(&'a str, Hit)> {
        let list: Vec<&Tpl> = group.into_iter().collect();
        best_in_turn(&list, |t| f.best(&t.img, area).map(|h| (t.name.as_str(), h)), |h| h.1.score)
    }

    // ---- which screen is this ----

    /// Is a found button as bright as its picture? A window darkens everything behind it.
    fn lit(&self, f: &Frame, key: &str, hit: Hit) -> bool {
        self.get(key).is_some_and(|t| f.grey().crop(hit.area()).mean() >= 0.8 * t.img.mean())
    }

    pub fn is_home(&self, f: &Frame) -> bool {
        let quarter = (f.w as i32 / 2, f.h as i32 / 2, f.w as i32, f.h as i32);
        self.find(f, "magic_items", 0.9, quarter).is_some() || HOME_MARKERS.iter().filter(|(k, area)| {
            self.best(f, k, *area).is_some_and(|h| h.score >= 0.8 && self.lit(f, k, h))
        }).count() >= 2
    }

    /// No button of the village anywhere, not even darkened: a scene that fills the screen.
    pub fn no_home_buttons(&self, f: &Frame) -> bool {
        !HOME_MARKERS.iter().any(|(k, area)| self.find(f, k, 0.7, *area).is_some())
    }

    pub fn has_next(&self, f: &Frame) -> bool {
        (f.w, f.h) == (1600, 900) && self.find(f, "next_button", 0.87, (1280, 530, 1600, 748)).is_some()
    }

    pub fn is_battle(&self, f: &Frame) -> bool {
        let (keys, area) = (["end_battle", "end_battle0.8", "surrender_battle"], (6, 502, 217, 749));
        self.any(f, &keys, 0.9, area) || (self.has_next(f) && self.any(f, &keys, 0.75, area))
    }

    pub fn is_battle_end(&self, f: &Frame) -> bool {
        self.end_button(f).is_some()
    }

    /// The green button below the result of a battle, and where it is. Updates of the game change its size and its icon,
    /// so its lettering counts, at any size near the known one.
    pub fn end_button(&self, f: &Frame) -> Option<(EndButton, Pt)> {
        let (w, h) = (f.w as f64, f.h as f64);
        let area = ((w * 0.35) as i32, (h * 0.6) as i32, (w * 0.65) as i32, h as i32);
        if !self.has_green_button(f, area) {
            return None; // most looks during a battle end here
        }
        if let Some(at) = self.find(f, "return_home", 0.85, area) {
            return Some((EndButton::Home, at));
        }
        if let Some(at) = self.find(f, "claim_reward", 0.85, area) {
            return Some((EndButton::Chest, at));
        }
        const SIZES: [f64; 9] = [1.0, 1.057, 1.03, 0.975, 0.95, 0.925, 0.9, 1.08, 1.1];
        if let Some(at) = self.find_scaled(f, "claim_text", area, 0.8, &SIZES) {
            return Some((EndButton::Card, at));
        }
        self.find_scaled(f, "return_home", area, 0.8, &SIZES).map(|at| (EndButton::Home, at))
    }

    /// Is there enough of the bright green that buttons have, and grass and trees do not?
    fn has_green_button(&self, f: &Frame, area: Area) -> bool {
        let (mut n, mut green) = (0, 0);
        for y in (area.1.max(0)..area.3.min(f.h as i32)).step_by(4) {
            for x in (area.0.max(0)..area.2.min(f.w as i32)).step_by(4) {
                let i = (y as usize * f.img.w + x as usize) * f.img.c;
                let p = [0, 1, 2].map(|c| f.img.d[i + c] as i32);
                n += 1;
                green += (p[1] > 150 && p[1] - p[0] > 70 && p[1] - p[2] > 35) as i32;
            }
        }
        green * 40 > n
    }

    pub fn is_builder_base(&self, f: &Frame) -> bool {
        self.find(f, "bb_detection", 0.85, None).is_some()
    }

    pub fn find_okay(&self, f: &Frame) -> Option<Pt> {
        self.find(f, "okay_button", 0.9, None)
    }

    /// The X of the white window of the Supercell Store ("Items Delivered"): white on both sides of its title and of its
    /// blue button. Only the X is given, a button in there could belong to an offer.
    pub fn store_window(&self, f: &Frame) -> Option<Pt> {
        if (f.w, f.h) != (1600, 900) {
            return None;
        }
        let share = |a: Area, low: &[i32], high: &[i32]| in_range(&hsv(&f.crop(a)), low, high).fill_ratio();
        let white = |a: Area| share(a, &[0, 0, 245], &[180, 8, 255]) > 0.95;
        let blue = || share((715, 630, 885, 690), &[100, 130, 200], &[118, 255, 255]) > 0.7;
        (white((360, 170, 640, 230)) && white((360, 620, 690, 720)) && white((910, 620, 1240, 720)) && blue()).then_some((1217, 199))
    }

    /// (name, its button, must the game load again) of an error window. On the whole screen a window without a known
    /// button counts too, with its own middle.
    pub fn error_window(&self, f: &Frame, threshold: f32, area: Area) -> Option<(&'static str, Pt, bool)> {
        let seen: Vec<_> = ERROR_POPUPS.iter().filter_map(|p| self.find(f, p.0, threshold, area).map(|at| (p, at))).collect();
        // parts of one window look like another: the one whose button is there as well is the right one
        seen.iter().find_map(|(p, _)| Some((p.0, self.find(f, p.1, threshold, area)?, p.2)))
            .or_else(|| seen.first().filter(|_| area == f.whole()).map(|(p, at)| (p.0, *at, p.2)))
    }

    // ---- numbers ----

    fn digit(samples: &[(char, Img)], glyph: &Img, needed: f32) -> Option<char> {
        let field = Field::new(&resize(glyph, 30, 40, Interp::Linear));
        let mut best = (needed, None);
        for (c, s) in samples {
            let score = field.scores(s).d.first().copied().unwrap_or(0.0);
            if score > best.0 {
                best = (score, Some(*c));
            }
        }
        best.1
    }

    /// The digit of a white-on-black glyph, letters of the village screens.
    pub fn digit_ui(&self, glyph: &Img) -> Option<char> {
        Self::digit(&self.digits_ui, glyph, 0.55)
    }

    /// The same for the letters of the battle end and the builder counter.
    pub fn digit_battle(&self, glyph: &Img) -> Option<char> {
        Self::digit(&self.digits_battle, glyph, 0.85)
    }

    /// Text colour as a mask twice the size, and the outer boxes in it from left to right.
    pub fn glyphs(&self, img: &Img, colour: ([i32; 3], [i32; 3])) -> (Img, Vec<Rect>) {
        if img.is_empty() {
            return (Img::default(), vec![]);
        }
        let mask = threshold(&scale(&in_range(&hsv(img), &colour.0, &colour.1), 2.0, 2.0, Interp::Linear), 180, 255, 0);
        let mut boxes: Vec<Rect> = outer_boxes(&mask).into_iter().filter(|b| b.h > 12 && b.w > 4).collect();
        boxes.sort_by_key(|b| b.x);
        (mask, boxes)
    }

    pub fn number(&self, mask: &Img, boxes: &[Rect]) -> Option<i64> {
        boxes.iter().filter_map(|b| self.digit_ui(&mask.crop_rect(*b).border(4, 0))).collect::<String>().parse().ok()
    }

    /// Gold and elixir in the storages, 0 when a counter can't be read.
    pub fn read_loot(&self, f: &Frame) -> (i64, i64) {
        let read = |a| {
            let (mask, boxes) = self.glyphs(&f.crop(a), WHITE);
            self.number(&mask, &boxes).unwrap_or(0)
        };
        (read(p::HOME_GOLD_REGION), read(p::HOME_ELIXIR_REGION))
    }

    fn loot_heading(&self, f: &Frame) -> Option<Hit> {
        self.best(f, "available_loot", p::ENEMY_LOOT_ANCHOR_SEARCH_REGION).filter(|h| h.score >= p::ENEMY_LOOT_ANCHOR_THRESHOLD)
    }

    /// Loot of the base on the screen: gold, elixir, dark elixir.
    pub fn enemy_loot(&self, f: &Frame) -> [i64; 3] {
        let heading = self.loot_heading(f);
        let (dx, dy) = heading.map_or((0, 0), |h| (h.x - p::ENEMY_LOOT_ANCHOR_TOP_LEFT.0, h.y - p::ENEMY_LOOT_ANCHOR_TOP_LEFT.1));
        let areas = [p::ENEMY_GOLD_REGION, p::ENEMY_ELIXIR_REGION, p::ENEMY_DARK_REGION].map(|a| (a.0 + dx, a.1 + dy, a.2 + dx, a.3 + dy));
        let read = |yellow: bool| areas.map(|a| {
            let part = f.crop(a);
            // snow next to the digits is a little darker than they are: a stricter white leaves it out
            let whites = [WHITE, ([0, 0, 225], [180, 40, 255]), ([0, 0, 240], [180, 25, 255])];
            let looks: &[_] = if yellow { &[YELLOW] } else { &whites };
            looks.iter().enumerate().find_map(|(i, c)| {
                let (mask, boxes) = self.glyphs(&part, *c);
                let boxes = loot_digits(boxes);
                // each box has to be a digit: a number with one left out is ten times too small
                let n = boxes.iter().map(|b| self.digit_ui(&mask.crop_rect(*b).border(4, 0))).collect::<Option<String>>()?.parse::<i64>().ok()?;
                (i == 0 || n >= 1000).then_some(n) // a speck alone looks like a 1
            }).unwrap_or(0)
        });
        // during a "2x" event the heading looks different and the numbers are yellow
        let mut loot = if self.has("available_loot") && heading.is_none() { read(true) } else { [0; 3] };
        if loot == [0; 3] {
            loot = read(false);
        }
        let limits = [15_000_000, 15_000_000, 1_000_000];
        std::array::from_fn(|i| if loot[i] <= limits[i] { loot[i] } else { 0 })
    }

    /// How full the storages are, 0 to 1: gold, elixir, dark elixir.
    pub fn storage_fill(&self, f: &Frame) -> [f64; 3] {
        let bars = [
            (p::LOOT_BAR_GOLD_REGION, [15, 110, 180], [32, 255, 255]),
            (p::LOOT_BAR_ELIXIR_REGION, [138, 90, 150], [156, 255, 255]),
            (p::LOOT_BAR_DARK_REGION, [128, 35, 35], [152, 255, 170]),
        ];
        bars.map(|((x1, y1, x2, y2), lo, hi)| (-3..=3).map(|dy| {
            let strip = f.crop((x1, y1 + dy, x2, y2 + dy));
            if strip.is_empty() {
                return 0.0;
            }
            let m = in_range(&hsv(&strip), &lo, &hi);
            // the bar fills from its right end; snowflakes and digits may cut short gaps into it
            let (mut start, mut gap) = (m.w, 0);
            for x in (0..m.w).rev() {
                if (0..m.h).any(|y| m.at(x, y) > 0) {
                    (start, gap) = (x, 0);
                } else {
                    gap += 1;
                    if gap > 6 {
                        break;
                    }
                }
            }
            (m.w - start) as f64 / m.w as f64
        }).fold(0.0, f64::max))
    }

    /// Which storages are full: gold, elixir, dark elixir.
    pub fn storage_full(&self, f: &Frame) -> [bool; 3] {
        self.storage_fill(f).map(|v| v >= 0.97)
    }

    pub fn builders_free(&self, f: &Frame) -> Option<i64> {
        let mask = in_range(&hsv(&f.crop(p::HOME_BUILDER_COUNT_REGION)), &[0, 0, 220], &[180, 30, 255]);
        let mut boxes: Vec<Rect> = outer_boxes(&mask).into_iter().filter(|b| b.h > 6 && b.h <= 30 && b.w > 2).collect();
        boxes.sort_by_key(|b| b.x);
        if boxes.len() < 3 {
            return None;
        }
        // the slash fills the least of its box
        let fill: Vec<f64> = boxes.iter().map(|b| mask.crop_rect(*b).fill_ratio()).collect();
        let slash = (0..boxes.len()).min_by(|&a, &b| fill[a].total_cmp(&fill[b]))?;
        boxes[..slash].iter().filter_map(|b| self.digit_battle(&mask.crop_rect(*b).border(4, 0))).collect::<String>().parse().ok()
    }

    /// Loot on the battle's end screen, bonus included. The numbers fade in one by one: read until two reads agree.
    pub fn battle_loot(&self, f: &Frame) -> [i64; 3] {
        let icon = |y: i32, lo: u8, hi: u8| {
            let h = hsv(&f.crop((856, y - 14, 888, y + 14)));
            let mid = |ch: usize| {
                let mut v = h.channel(ch).d;
                v.sort_unstable();
                v.get(v.len() / 2).copied().unwrap_or(0)
            };
            (lo..=hi).contains(&mid(0)) && mid(1) > 130
        };
        // without dark elixir the two rows sit lower
        let two = icon(441, 18, 32) && icon(508, 138, 156) && !(icon(413, 18, 32) && icon(473, 138, 156));
        let read = |a: Area| {
            let mask = threshold(&f.grey().crop(a), 200, 255, 0);
            let mut boxes: Vec<Rect> = outer_boxes(&mask).into_iter().filter(|b| b.h > 8 && b.w > 4).collect();
            boxes.sort_by_key(|b| b.x);
            boxes.iter().filter_map(|b| self.digit_battle(&mask.crop_rect(*b).border(4, 0))).collect::<String>().parse().unwrap_or(0i64)
        };
        let (gold, elixir) = if two {
            (p::BATTLE_GOLD_TWO_ROWS_REGION, p::BATTLE_ELIXIR_TWO_ROWS_REGION)
        } else {
            (p::BATTLE_GOLD_TOP_REGION, p::BATTLE_ELIXIR_TOP_REGION)
        };
        [read(gold) + read(p::BATTLE_GOLD_BOTTOM_REGION), read(elixir) + read(p::BATTLE_ELIXIR_BOTTOM_REGION),
         if two { 0 } else { read(p::BATTLE_DARK_TOP_REGION) } + read(p::BATTLE_DARK_BOTTOM_REGION)]
    }

    pub fn battle_stars(&self, f: &Frame) -> usize {
        p::BATTLE_STAR_POINTS.iter().filter(|(x, y)| f.grey().crop((x - 20, y - 20, x + 20, y + 20)).mean() > 150.0).count()
    }

    // ---- places ----

    /// (name, middle of the building, score) of the Town Hall, None when none is recognised.
    pub fn townhall(&self, f: &Frame) -> Option<(String, Pt, f32)> {
        let group = self.group("townhall");
        let level = |n: &str| n.split('_').next().unwrap_or("").chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
        let mut list: Vec<&Tpl> = group.values().collect();
        list.sort_by_key(|t| (-level(&t.name), t.name.clone()));
        let mut best: Option<(String, Pt, f32)> = None;
        for t in list {
            let mut m = f.scores(&t.img, f.whole());
            while !m.d.is_empty() {
                let b = m.min_max();
                if b.max < TH_MIN.max(best.as_ref().map_or(0.0, |b| b.2)) {
                    break;
                }
                let (w, h) = (t.img.w as i32, t.img.h as i32);
                let at = (b.max_at.0 + w / 2, b.max_at.1 + h / 2);
                m.blank(b.max_at, (b.max_at.0 + w, b.max_at.1 + h), 0.0);
                if inside_polygon(&p::TH_ZONE_POLY, at.0, at.1) {
                    best = Some((t.name.clone(), at, b.max));
                    break;
                }
            }
            if best.as_ref().is_some_and(|b| b.2 >= TH_SURE) {
                break;
            }
        }
        best.map(|(name, at, score)| {
            let name = name.split('_').next().unwrap_or("").to_string();
            // the picture of level 19 is its roof only
            let below = if name == "th19" { 40 } else { 0 };
            (name, (at.0, at.1 + below), score)
        })
    }

    pub fn wall_level(&self, f: &Frame) -> Option<u32> {
        let g = self.group("walls");
        let (name, hit) = self.best_of(f, g.values(), p::WALL_LEVEL_CHECK_REGION)?;
        (hit.score > 0.7).then(|| name.trim_start_matches("lvl").parse().ok()).flatten()
    }

    /// The Wall line of the builder menu, the lowest one on the screen.
    pub fn wall_line(&self, f: &Frame) -> Option<Pt> {
        let t = self.get("wall_upgrade")?;
        f.all(&t.img, p::UPGRADE_LIST_REGION, 0.9, 20, 12).into_iter().max_by_key(|h| h.y).map(|h| h.centre())
    }

    /// The army slots of the army screen, top to bottom.
    pub fn army_bars(&self, f: &Frame) -> Vec<Pt> {
        let Some(t) = self.get("army_bar") else { return vec![] };
        let mut v: Vec<Pt> = f.all(&t.img, (665, 127, 1268, 894), 0.9, 10_000, t.img.h as i32 + 1).iter().map(Hit::centre).collect();
        v.sort_by_key(|a| a.1);
        v
    }

    /// A request button that can be pressed (a grey one can't).
    pub fn request_button(&self, f: &Frame, cake_too: bool) -> Option<Pt> {
        if let Some(at) = self.find(f, "cc_cake", 0.85, None).filter(|_| cake_too) {
            return Some(at);
        }
        let hit = self.best(f, "request_available", None).filter(|h| h.score >= 0.85)?;
        (hsv(&f.crop(hit.area())).channel(1).mean() >= 10.0).then(|| hit.centre())
    }

    /// A price in red: it can't be paid.
    pub fn cost_is_red(&self, f: &Frame, area: Area) -> bool {
        let img = f.crop(area);
        if img.is_empty() {
            return false;
        }
        let h = hsv(&img);
        in_range(&h, &[0, 80, 150], &[10, 255, 255]).or(&in_range(&h, &[170, 80, 150], &[180, 255, 255])).fill_ratio() > 0.05
    }
}

/// Best result over a list: the first one alone, so the others find the shared sums and spectrum ready.
pub fn best_in_turn<T: Sync, R: Send>(list: &[T], look: impl Fn(&T) -> Option<R> + Sync, score: impl Fn(&R) -> f32 + Sync) -> Option<R> {
    let (first, rest) = list.split_first()?;
    let better = |a: R, b: R| if score(&b) > score(&a) { b } else { a };
    let one = look(first);
    let other = rest.par_iter().filter_map(&look).reduce_with(better);
    match (one, other) {
        (Some(a), Some(b)) => Some(better(a, b)),
        (a, b) => a.or(b),
    }
}

/// The boxes that belong to the loot number: 1 to 3 digits, then groups of three. Snow and clouds behind the panel
/// also look white; a number that does not follow the pattern is not read at all rather than read wrong.
fn loot_digits(boxes: Vec<Rect>) -> Vec<Rect> {
    let mut b: Vec<Rect> = boxes.into_iter().filter(|b| (28..=44).contains(&b.h) && b.w <= 40).collect();
    if b.is_empty() {
        return b;
    }
    let mut tops: Vec<i32> = b.iter().map(|b| b.y).collect();
    tops.sort_unstable();
    let top = (tops[(tops.len() - 1) / 2] + tops[tops.len() / 2]) as f64 / 2.0;
    b.retain(|b| (b.y as f64 - top).abs() <= 8.0);
    let Some(first) = b.first() else { return vec![] };
    let mut groups = vec![vec![*first]];
    for w in b.windows(2) {
        let gap = w[1].x - (w[0].x + w[0].w);
        if gap > 34 {
            break;
        }
        if gap > 13 {
            groups.push(vec![]);
        }
        groups.last_mut().unwrap().push(w[1]);
    }
    if groups[0].len() > 3 {
        return vec![];
    }
    let mut keep = groups[0].clone();
    for g in &groups[1..] {
        if g.len() < 3 {
            return vec![];
        }
        keep.extend(&g[..3]);
        if g.len() > 3 {
            break;
        }
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(xs: &[i32]) -> Vec<Rect> {
        xs.iter().map(|&x| Rect { x, y: 10, w: 20, h: 32 }).collect()
    }

    #[test]
    fn only_whole_loot_numbers() {
        // 918 615 with a patch of snow behind it
        assert_eq!(loot_digits(row(&[0, 26, 52, 94, 120, 146, 172])).len(), 6);
        assert_eq!(loot_digits(row(&[0, 26, 52, 94, 120, 146, 250])).len(), 6);
        assert_eq!(loot_digits(row(&[0, 42, 68, 94])).len(), 4);
        // a digit is missing: no number
        assert!(loot_digits(row(&[0, 42, 68])).is_empty());
        assert!(loot_digits(row(&[0, 26, 52, 78])).is_empty());
        assert!(loot_digits(vec![]).is_empty());
    }
}
