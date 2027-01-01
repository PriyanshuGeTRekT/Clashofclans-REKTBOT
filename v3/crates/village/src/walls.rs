//! Walls: gold and elixir that would only fill the storages go into walls.
//!
//! The Build menu has one row per wall level ("Wall x 134"). A tap on it selects a wall and shows buttons left of the
//! menu: "Upgrade More" (then -1 / +10 / +1) and one Upgrade button per way to pay. A player with Wall Rings also gets a
//! button that spends those, and the bag with the magic items lies under the menu's tabs. So nothing is tapped that was
//! not just seen, and only a button with a price in gold or elixir is ever pressed.
use crate::menu::{self, Tab};
use crate::names::Levels;
use crate::window;
use crate::reading::{self, count, differs, digit, fit, icon, Loot};
use core3::{say, Area, Bot, Frame, Hit, Img, Pt, Res};
use imgproc::{blobs, gray, match_template, resize, scale, threshold, Field, Interp};

const NONE_LEFT: f64 = 3600.0; // no wall can be upgraded: look again after this
const TRY_AGAIN: f64 = 600.0; // something did not work out
const SOON: f64 = 180.0; // the menu did not open
const SEARCH_SECONDS: f64 = 120.0; // without finding anything to do
const MOST_WALLS: i64 = 300; // per press

/// Left of the menu, where the buttons of the selected wall are.
const PANEL: Area = (150, 380, 1170, 900);
const TITLE: Area = (160, 400, 1170, 800);
const ASK_OKAY: Area = (800, 440, 1160, 720);
/// The counters move this far to the left while the menu is open.
const MENU_SHIFT: i32 = 432;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Village {
    Home,
    BuilderBase,
}

impl Village {
    fn tab(self) -> Tab {
        if self == Village::Home { Tab::Builders } else { Tab::Master }
    }

    fn levels(self, b: &Bot) -> Levels {
        if self == Village::Home { Levels::parse(&b.cfg().text("WALL_LEVELS")) } else { Levels::Every }
    }

    /// Per account, per resource and for the chosen levels: with other levels chosen the bot looks again at once.
    fn timer(self, b: &Bot, l: Loot) -> String {
        format!("walls {self:?} {} {:?}", l.name(), self.levels(b))
    }
}

/// Could a wall of this village take gold or elixir? False for a while after a look found none (the Forge and others ask,
/// to know whether loot is still needed for walls).
pub fn any_left(b: &Bot, v: Village) -> bool {
    [Loot::Gold, Loot::Elixir].iter().any(|l| b.due(&v.timer(b, *l)))
}

pub fn due(b: &Bot) -> bool {
    b.cfg().on("UPGRADE_WALLS") && any_left(b, Village::Home)
}

/// Call it on the home village in every round: one look at the storages, the menu opens only when one is full enough.
pub fn run(b: &Bot) -> Res<()> {
    let cfg = b.cfg();
    if !cfg.on("UPGRADE_WALLS") {
        return Ok(());
    }
    let f = b.grab()?;
    if b.vision.builders_free(&f) == Some(0) || b.vision.find(&f, "upgrade_goblin_helper", 0.85, (1420, 635, 1488, 683)).is_some() {
        if b.due("walls busy") {
            say!("[WALL] All builders are busy, walls need a free one. \"Keep builders free\" leaves one for them");
            b.later("walls busy", TRY_AGAIN);
        }
        return Ok(());
    }
    let percent = cfg.int("WALL_MIN_FILL");
    let need = if percent == 0 { 0.9 } else { percent.clamp(10, 100) as f64 / 100.0 };
    let fill = b.vision.storage_fill(&f);
    say!("[WALL] Storages: gold {:.0}%, elixir {:.0}% full, walls start at {:.0}%", fill[0] * 100.0, fill[1] * 100.0, need * 100.0);
    upgrade(b, Village::Home, [fill[0] >= need, fill[1] >= need]).map(|_| ())
}

pub(crate) fn builder_base_due(b: &Bot) -> bool {
    b.cfg().on("BB_UPGRADE_WALLS") && any_left(b, Village::BuilderBase)
}

/// Walls of the Builder Base. Its storage bars don't fill like those at home, so the amounts decide.
pub fn run_builder_base(b: &Bot) -> Res<()> {
    if !builder_base_due(b) {
        return Ok(());
    }
    let f = b.grab()?;
    if b.vision.builders_free(&f).unwrap_or(0) == 0 {
        say!("[WALL] Builder Base walls: no free builder");
        return Ok(());
    }
    let need = b.cfg().int("BB_WALL_MIN_LOOT");
    let (gold, elixir) = b.vision.read_loot(&f);
    say!("[WALL] Builder Base: {gold} gold / {elixir} elixir, walls start at {need}");
    upgrade(b, Village::BuilderBase, [gold > 0 && gold >= need, elixir > 0 && elixir >= need]).map(|_| ())
}

/// Spend what is ready. Gives the number of walls that were paid.
fn upgrade(b: &Bot, v: Village, full: [bool; 2]) -> Res<i64> {
    let ready: Vec<Loot> = [Loot::Gold, Loot::Elixir].into_iter().zip(full).filter(|(l, full)| *full && b.due(&v.timer(b, *l))).map(|x| x.0).collect();
    if ready.is_empty() {
        return Ok(0);
    }
    let levels = v.levels(b);
    if levels == Levels::Only(vec![]) {
        say!("[WALL] \"Which wall levels\" holds no wall level, so no walls are upgraded. Choose the levels again");
        ready.iter().for_each(|l| b.later(&v.timer(b, *l), NONE_LEFT));
        return Ok(0);
    }
    say!("[WALL] Enough {}, starting wall upgrades", ready.iter().map(|l| l.name()).collect::<Vec<_>>().join(" and "));
    let mut s = Search { b, v, levels, ready, tried: vec![], failed: vec![], paid: vec![], cheapest: None, other: false, dear: false, trouble: false, single: false, down: false, total: 0 };
    let end = s.through()?;
    for l in std::mem::take(&mut s.ready) {
        let (wait, why) = match end {
            _ if s.paid.contains(&l) => continue, // it fills up again first
            End::NoMenu => (SOON, "the wall list did not open"),
            // seen from end to end and in the right tab: only then there is nothing to upgrade
            End::WholeList if s.trouble => (TRY_AGAIN, "the buttons of a wall did not come up"),
            End::WholeList if s.dear => (TRY_AGAIN, "not enough for a single wall"),
            End::WholeList if s.other => (NONE_LEFT, "no wall takes it now"),
            End::WholeList => (NONE_LEFT, "there are no walls to upgrade"),
            End::TimeUp if s.cheapest.is_none() && s.tried.is_empty() && !s.trouble && s.failed.is_empty() => (NONE_LEFT, "no wall in the part of the list that was seen"),
            End::TimeUp => (TRY_AGAIN, "the search took too long"),
        };
        say!("[WALL] {}: {why}, next look in {:.0} minutes", l.name(), wait / 60.0);
        b.later(&v.timer(b, l), wait);
    }
    menu::close(b)?;
    b.tap_away()?; // lets go of the last wall
    b.wait(0.4)?;
    say!("[WALL] Wall upgrades finished: {} wall(s)", s.total);
    Ok(s.total)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    WholeList,
    NoMenu,
    TimeUp,
}

/// A "Wall x N" row of the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub at: Pt,
    pub loot: Option<Loot>,
    /// price of one wall
    pub price: Option<i64>,
    pub affordable: bool,
}

/// The wall rows that are wholly on the screen, top to bottom.
pub fn rows(b: &Bot, f: &Frame) -> Vec<Row> {
    let Some(t) = b.vision.get("wall_upgrade") else { return vec![] };
    let mut out: Vec<Row> = f.all(&t.img, menu::LIST, 0.9, 10_000, 30).iter().map(|h| h.centre())
        .filter(|at| at.1 - 18 >= menu::LIST.1 && at.1 + 44 <= menu::LIST.3)
        .map(|at| {
            let digits = (1380, at.1 + 2, 1562, at.1 + 40);
            Row {
                at,
                loot: icon(f, (1530, at.1 + 2, 1598, at.1 + 45), 15, false),
                price: reading::price(f, digits),
                affordable: !reading::is_red(f, digits),
            }
        }).collect();
    out.sort_by_key(|r| r.at.1);
    out
}

/// The selected row has a white frame.
pub fn is_selected(f: &Frame, row: Row) -> bool {
    let edge = f.crop((1182, row.at.1 - 5, 1183, row.at.1 + 30));
    !edge.is_empty() && edge.d.iter().all(|v| *v > 200)
}

fn picture(f: &Frame, row: Row) -> Img {
    gray(&f.crop((1190, row.at.1 - 18, 1525, row.at.1 + 44)))
}

/// The same row on another page scores 0.99 and more, rows of other levels or counts 0.94 at most.
fn same_row(a: &Img, b: &Img) -> bool {
    if (a.w, a.h) != (b.w, b.h) || a.h < 50 {
        return false;
    }
    let m = match_template(a, &b.crop((4, 4, b.w as i32 - 4, b.h as i32 - 4)));
    !m.d.is_empty() && m.min_max().max >= 0.98
}

/// An Upgrade button that takes gold or elixir.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pay {
    pub loot: Loot,
    pub at: Pt,
    pub total: Option<i64>,
    /// the total can't be paid
    pub red: bool,
    digits: Area,
}

/// The buttons of the selected wall.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Panel {
    pub more: Option<Pt>,
    pub add10: Option<Pt>,
    pub add1: Option<Pt>,
    pub remove: Option<Pt>,
    pub pay: Vec<Pay>,
    /// Upgrade buttons that ask for something else (Wall Rings): never tapped
    pub others: usize,
}

impl Panel {
    pub fn read(b: &Bot, f: &Frame) -> Panel {
        let find = |key: &str| -> Vec<Hit> {
            b.vision.get(key).map(|t| f.all(&t.img, PANEL, 0.72, t.img.w as i32, t.img.h as i32)).unwrap_or_default()
        };
        let one = |key: &str| find(key).first().map(Hit::centre);
        let mut p = Panel { more: one("wallui_more"), add10: one("wallui_add10"), add1: one("wallui_add1"), remove: one("wallui_remove"), ..Panel::default() };
        for h in find("wallui_upgrade_multi").into_iter().chain(find("wallui_upgrade_one")) {
            if p.pay.iter().any(|x| (x.at.0 - h.centre().0).abs() < 40 && (x.at.1 - h.centre().1).abs() < 40) {
                continue;
            }
            match pay_button(f, h).filter(|x| !p.pay.iter().any(|o| o.loot == x.loot)) {
                Some(x) => p.pay.push(x),
                None => p.others += 1,
            }
        }
        p
    }

    pub fn is_empty(&self) -> bool {
        self.pay.is_empty() && self.more.is_none()
    }

    pub fn pays(&self, l: Loot) -> Option<Pay> {
        self.pay.iter().copied().find(|p| p.loot == l)
    }
}

/// The price stands above the word "Upgrade", its icon at the right end. Wall Rings are counted in ones and twos and have
/// an icon of their own, the cheapest wall costs four digits.
fn pay_button(f: &Frame, h: Hit) -> Option<Pay> {
    let digits = (h.x - 8, h.y - 30, h.x + 100, h.y - 3);
    let loot = icon(f, (h.x + 100, h.y - 30, h.x + 124, h.y - 3), 15, false)?;
    let (length, total) = reading::price_on_beige(f, digits);
    let red = count(f, digits, reading::is_salmon) >= 25;
    (length >= 4).then_some(Pay { loot, at: h.centre(), total, red, digits })
}

/// The level in "Wall (Level 15)" or "Wall (Level 15)x 4". Only given when every piece up to the closing bracket is a
/// digit: 19 never becomes 1.
pub fn level(b: &Bot, f: &Frame) -> Option<u32> {
    let (title, bracket) = (b.vision.get("wallui_title")?, b.vision.get("wallui_bracket")?);
    let img = f.crop(TITLE);
    // cream letters; the labels of the village around them are white
    let d = img.d.chunks_exact(3).map(|p| {
        let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
        if r > 215 && g > 215 && b > 120 && b < 222 && r - b > 25 { 255 } else { 0 }
    }).collect();
    let cream = Img { w: img.w, h: img.h, c: 1, d };
    let m = match_template(&cream, &title.img);
    let best = (!m.d.is_empty()).then(|| m.min_max()).filter(|m| m.max >= 0.87)?; // walls 0.98, other buildings 0.86 at most
    let (x, y) = (best.max_at.0 + title.img.w as i32, best.max_at.1);
    let line = cream.crop((x, y - 2, x + 90, y + title.img.h as i32 + 2));
    let mut pieces = blobs(&line, true).0;
    pieces.sort_by_key(|p| p.rect.x);
    let (mut number, mut end) = (String::new(), 0);
    for p in pieces.iter().filter(|p| p.rect.h >= 22 && p.area >= 60) {
        if p.rect.x - end > if number.is_empty() { 22 } else { 8 } {
            return None; // a digit is missing in between
        }
        end = p.rect.x + p.rect.w;
        let glyph = resize(&threshold(&scale(&line.crop_rect(p.rect), 2.0, 2.0, Interp::Linear), 180, 255, 0), 20, 28, Interp::Linear);
        if fit(&Field::new(&glyph), &bracket.img) >= 0.8 {
            return number.parse().ok().filter(|n| (1..=crate::names::WALL_LEVELS).contains(n));
        }
        let (c, score) = digit(&glyph);
        if score < 0.62 {
            return None;
        }
        number.push(c);
    }
    None
}

/// Gold or elixir while the menu is open.
pub fn loot_beside_menu(b: &Bot, f: &Frame, l: Loot) -> Option<i64> {
    let a = if l == Loot::Gold { core3::points::HOME_GOLD_REGION } else { core3::points::HOME_ELIXIR_REGION };
    let (mask, boxes) = b.vision.glyphs(&f.crop((a.0 - MENU_SHIFT, a.1, a.2 - MENU_SHIFT, a.3)), core3::vision::WHITE);
    b.vision.number(&mask, &boxes).filter(|n| *n > 0)
}

/// What the question after the Upgrade button says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question {
    Fine,
    Wrong,
}

/// "Do you really want to upgrade the selected Walls for 192000 Builder Gold?" Anything about rings or gems, or about
/// something else altogether, is not confirmed. When nothing can be read the button that was pressed has to be proof enough:
/// its price and icon were checked.
pub fn question(text: &str, l: Loot, total: Option<i64>) -> Question {
    let t = text.to_lowercase();
    let word = |w: &str| t.split(|c: char| !c.is_alphanumeric()).any(|x| x == w || x.strip_suffix('s') == Some(w));
    if word("gem") || word("ring") || word("wallring") {
        return Question::Wrong;
    }
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    // a letter or two are no text: the reader sees such things in edges and patterns too
    let unread = !t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 4);
    let fits = (unread && digits.len() < 3) || word(l.name()) || total.is_some_and(|n| digits.contains(&n.to_string()));
    if fits { Question::Fine } else { Question::Wrong }
}

/// "Upgrade Wall to Level 20?" A title that cannot be read says nothing, another building does.
pub fn window_is_for_walls(title: &str) -> bool {
    let t = title.to_lowercase();
    t.contains("wall") && !t.contains("ring") || !t.contains("level") && !t.contains("upgrade")
}

/// Do the prices on this page of the list go up from top to bottom?
fn rises(f: &Frame) -> bool {
    let prices: Vec<i64> = menu::cards(f).iter().filter_map(|c| c.price(f)).collect();
    let up = prices.windows(2).filter(|w| w[1] > w[0]).count();
    let down = prices.windows(2).filter(|w| w[1] < w[0]).count();
    up >= 3 && up >= 3 * down
}

/// What the game shows after the Upgrade button was pressed.
#[derive(Clone, Copy)]
enum Asked {
    Okay(Pt),
    Window,
    Nothing,
}

struct Search<'a> {
    b: &'a Bot,
    v: Village,
    levels: Levels,
    /// what can still be spent
    ready: Vec<Loot>,
    /// rows that were looked at: a page shows some of them again
    tried: Vec<Img>,
    /// rows whose buttons did not come up: they get a second try
    failed: Vec<Img>,
    /// what walls were paid with on this visit
    paid: Vec<Loot>,
    /// lowest price seen
    cheapest: Option<i64>,
    /// walls were seen that take something else, or are of a level that was not chosen
    other: bool,
    /// walls were seen that cost more than there is
    dear: bool,
    trouble: bool,
    /// too many walls were added once and could not be taken off again
    single: bool,
    /// the list is gone through from top to bottom
    down: bool,
    total: i64,
}

enum Outcome {
    Paid,
    No,
    /// no buttons, or the menu closed
    Failed,
}

impl Search<'_> {
    /// From the lowest row up to the first one; the walls are near the end of the list, the cheap ones lowest.
    fn through(&mut self) -> Res<End> {
        let b = self.b;
        let Some(mut f) = self.cheap_end()? else { return Ok(End::NoMenu) };
        let (mut lost_menu, mut give_up) = (0, b.now() + SEARCH_SECONDS);
        loop {
            b.pause_point()?;
            if self.ready.is_empty() {
                return Ok(End::WholeList);
            }
            if b.now() > give_up {
                return Ok(End::TimeUp);
            }
            if !menu::is_open(b, &f) {
                lost_menu += 1;
                if lost_menu > 2 {
                    return Ok(End::NoMenu);
                }
                match self.cheap_end()? {
                    Some(again) => f = again,
                    None => return Ok(End::NoMenu),
                }
            }
            if let Some(row) = self.next_row(&f) {
                let look = picture(&f, row);
                match self.row(&f, row)? {
                    Outcome::Paid => {
                        // a wall that went up a level may be in a row that was refused before
                        self.tried.clear();
                        give_up = b.now() + SEARCH_SECONDS;
                    }
                    Outcome::No => self.tried.push(look),
                    Outcome::Failed => {
                        self.trouble |= self.failed.iter().any(|x| same_row(x, &look));
                        self.failed.push(look);
                    }
                }
                f = b.grab()?;
                continue;
            }
            let top = (1218 + fastrand::i32(0..340), 126 + fastrand::i32(0..85));
            let low = (1221 + fastrand::i32(0..329), 550 + fastrand::i32(0..142));
            let mut moved = false;
            for _ in 0..2 {
                b.swipe(if self.down { (low.0, low.1, top.0, top.1, 600) } else { (top.0, top.1, low.0, low.1, 600) })?;
                let next = menu::settled(b)?;
                moved = !menu::same_page(&f, &next, 0.01);
                f = next;
                if moved {
                    break;
                }
            }
            if !moved {
                return Ok(End::WholeList);
            }
        }
    }

    /// The end of the list where the cheap walls are. In some villages that is the bottom, in others the top.
    fn cheap_end(&mut self) -> Res<Option<Frame>> {
        if menu::open(self.b, self.v.tab())?.is_none() {
            return Ok(None);
        }
        let f = self.end(false)?;
        self.down = f.as_ref().is_some_and(rises);
        if self.down { self.end(true) } else { Ok(f) }
    }

    /// The first or the last page of the list.
    fn end(&self, top: bool) -> Res<Option<Frame>> {
        let b = self.b;
        let mut f = b.grab()?;
        let mut still = 0;
        for _ in 0..12 {
            let (x, y) = (1221 + fastrand::i32(0..329), 580 + fastrand::i32(0..142));
            let (x2, y2) = (1218 + fastrand::i32(0..340), 126 + fastrand::i32(0..85));
            b.swipe(if top { (x2, y2, x, y, 150) } else { (x, y, x2, y2, 150) })?;
            let next = menu::settled(b)?;
            still = if menu::same_page(&f, &next, 0.01) { still + 1 } else { 0 };
            f = next;
            if still >= 2 {
                break;
            }
        }
        Ok(menu::is_open(b, &f).then_some(f))
    }

    fn next_row(&mut self, f: &Frame) -> Option<Row> {
        let mut list = rows(self.b, f);
        if list.is_empty() {
            return None;
        }
        self.cheapest = list.iter().filter_map(|r| r.price).chain(self.cheapest).min();
        let have: Vec<Option<i64>> = self.ready.iter().map(|l| loot_beside_menu(self.b, f, *l)).collect();
        // matching icon first, then from the cheap end on
        let down = self.down;
        list.sort_by_key(|r| (!r.loot.is_some_and(|l| self.ready.contains(&l)), if down { r.at.1 } else { -r.at.1 }));
        list.into_iter().find(|r| {
            let look = picture(f, *r);
            if self.tried.iter().any(|t| same_row(t, &look)) || self.failed.iter().filter(|t| same_row(t, &look)).count() > 1 {
                return false;
            }
            // too dear for everything that is ready: no need to select it
            let too_dear = r.price.is_some_and(|p| have.iter().all(|h| h.is_some_and(|h| h < p)));
            if too_dear {
                self.dear = true;
                self.tried.push(look);
            }
            !too_dear
        })
    }

    /// Select a row and pay for as many of its walls as the loot allows.
    fn row(&mut self, f: &Frame, row: Row) -> Res<Outcome> {
        let b = self.b;
        let Some((f, p)) = self.select(f, row)? else {
            say!("[WALL] The buttons of the wall row at y={} did not come up", row.at.1);
            return Ok(Outcome::Failed);
        };
        if p.others > 0 {
            menu::once(b, "rings", "Walls: a button that spends magic items is on the screen, it is left alone");
        }
        if self.levels != Levels::Every {
            let mut l = level(b, &f);
            if l.is_none() {
                b.wait(0.6)?; // the text can still be on its way in
                l = level(b, &b.grab()?);
            }
            match l {
                Some(l) if self.levels.allow(l) => {}
                Some(l) => {
                    say!("[WALL] The walls at y={} are level {l}: not a chosen level", row.at.1);
                    self.other = true;
                    return Ok(Outcome::No);
                }
                None => {
                    say!("[WALL] The level of the walls at y={} cannot be read, leaving them alone", row.at.1);
                    b.save_picture(&f, "wall_level");
                    self.trouble = true;
                    return Ok(Outcome::No);
                }
            }
        }
        let Some(l) = self.ready.iter().copied().find(|l| p.pays(*l).is_some_and(|x| !x.red)) else {
            let shown: Vec<&str> = p.pay.iter().map(|x| x.loot.name()).collect();
            say!("[WALL] The walls at y={} can't be paid with what is ready (buttons: {})", row.at.1, if shown.is_empty() { "none".into() } else { shown.join(", ") });
            let dear = self.ready.iter().any(|l| p.pays(*l).is_some());
            self.dear |= dear;
            self.other |= !dear;
            return Ok(Outcome::No);
        };
        self.pay(row, l)
    }

    /// Tap the row until it is the selected one and its buttons are there.
    fn select(&self, f: &Frame, row: Row) -> Res<Option<(Frame, Panel)>> {
        let b = self.b;
        let had_buttons = !Panel::read(b, f).is_empty();
        for _ in 0..2 {
            b.tap_small((row.at.0 + 100, row.at.1))?;
            b.wait(0.5)?;
            // buttons of the row before can still be there when a tap did not arrive: the white frame tells
            let seen = b.wait_until(2.0, 0.3, |b, f| {
                if !menu::is_open(b, f) {
                    return Ok(Some(None));
                }
                let p = Panel::read(b, f);
                Ok((!p.is_empty() && (is_selected(f, row) || !had_buttons)).then_some(Some(p)))
            })?;
            match seen {
                Some(Some(p)) => {
                    let f = b.grab()?;
                    return Ok(Some((f, p)));
                }
                Some(None) => return Ok(None), // the menu closed: a second tap would land in the village
                None => {}
            }
        }
        Ok(None)
    }

    fn pay(&mut self, row: Row, l: Loot) -> Res<Outcome> {
        let b = self.b;
        let mut f = b.grab()?;
        let mut p = Panel::read(b, &f);
        if let Some(more) = p.more.filter(|_| !self.single) {
            b.tap_small(more)?;
            b.wait(0.4)?;
            // one wall of a level has no "Upgrade More": then its single Upgrade button is used
            b.wait_until(2.0, 0.3, |b, f| Ok(Some(()).filter(|_| Panel::read(b, f).add1.is_some())))?;
            f = b.grab()?;
            p = Panel::read(b, &f);
        }
        let Some(mut now) = p.pays(l).filter(|_| menu::is_open(b, &f)) else { return Ok(Outcome::Failed) };
        let have = loot_beside_menu(b, &f, l);
        let each = now.total.or(row.price);
        let most = match (have, each) {
            (Some(have), Some(each)) if each > 0 => (have / each).clamp(1, MOST_WALLS),
            _ => MOST_WALLS,
        };
        let mut n = 1;
        let (mut tens, mut missed) = (true, 0);
        while !self.single && n < most && !now.red {
            let ten = p.add10.filter(|_| tens && most - n >= 10);
            let Some(at) = ten.or(p.add1) else { break };
            let before = (f, now);
            b.tap_small(at)?;
            b.wait(0.35)?;
            f = b.grab()?;
            p = Panel::read(b, &f);
            match p.pays(l).filter(|_| menu::is_open(b, &f)) {
                Some(x) => now = x,
                None => return Ok(Outcome::Failed),
            }
            let grown = match (now.total, before.1.total) {
                (Some(a), Some(b)) => a > b,
                _ => differs(&before.0, &f, now.digits) >= 1.0,
            };
            if grown {
                missed = 0;
                n = match (now.total, each) {
                    // the last "+10" of a level adds fewer than ten
                    (Some(t), Some(e)) if e > 0 && t % e == 0 => t / e,
                    _ => n + if ten.is_some() { 10 } else { 1 },
                };
            } else if missed == 0 {
                missed = 1; // a tap can get lost
            } else if ten.is_some() {
                (tens, missed) = (false, 0);
            } else {
                break; // no more walls of this level
            }
        }
        let mut guard = 0;
        while now.red && n > 1 && guard < 40 {
            let Some(less) = p.remove else { break };
            b.tap_small(less)?;
            b.wait(0.35)?;
            f = b.grab()?;
            p = Panel::read(b, &f);
            let Some(x) = p.pays(l) else { return Ok(Outcome::Failed) };
            now = x;
            n -= 1;
            guard += 1;
        }
        if now.red {
            b.save_picture(&f, &format!("wall_{}_stopped", l.name()));
            say!("[WALL] The total is still red. Upgrading one wall at a time instead");
            menu::close(b)?; // lets go of the walls that were added
            let again = !self.single;
            self.single = true;
            self.trouble |= !again;
            return Ok(if again { Outcome::Failed } else { Outcome::No });
        }
        self.press(l, now, n, each, have)
    }

    /// Press Upgrade, answer the question, and count what was really paid.
    fn press(&mut self, l: Loot, button: Pay, n: i64, each: Option<i64>, before: Option<i64>) -> Res<Outcome> {
        let b = self.b;
        say!("[WALL] Upgrading {n} wall(s) with {}", l.name());
        b.tap_small(button.at)?;
        b.wait(0.5)?;
        // several walls: a question with Okay. A single one: the big window "Upgrade Wall to Level 20?" with Confirm.
        // Some versions don't ask, then the loot goes down at once
        let asked = b.wait_until(3.0, 0.3, |b, f| {
            if let Some(okay) = b.vision.find(f, "okay_button", 0.85, ASK_OKAY) {
                return Ok(Some(Asked::Okay(okay)));
            }
            if menu::is_open(b, f) {
                let paid = loot_beside_menu(b, f, l).zip(before).is_some_and(|(now, before)| now < before);
                return Ok(paid.then_some(Asked::Nothing));
            }
            Ok(window::is_open(b, f).then_some(Asked::Window))
        })?;
        if let Some(Asked::Window) = asked {
            b.wait(0.4)?; // it can still be growing
            let f = b.grab()?;
            let fits = window_is_for_walls(&window::title(&f));
            let Some(at) = window::confirm_button(b, &f).filter(|at| fits && window::pays_with(&f, *at) == Some(l)) else {
                say!("[WALL] The window that opened has no Confirm for walls that can be paid with {}, closing it", l.name());
                b.save_picture(&f, "wall_window");
                window::close(b)?;
                return self.give_up(l);
            };
            b.tap(at)?;
            b.wait(0.8)?;
            window::close(b)?; // it stays when nothing was paid
        }
        if let Some(Asked::Okay(okay)) = asked {
            let f = b.grab()?;
            let text = reading::words(&f, (400, 180, 1200, okay.1 - 50), 6);
            if question(&text, l, button.total) == Question::Wrong {
                say!("[WALL] This question is not about {}, answering Cancel", l.name());
                b.save_picture(&f, "wall_question");
                b.tap((okay.0 - 345, okay.1))?;
                b.wait(0.8)?;
                return self.give_up(l);
            }
            b.tap(okay)?;
            b.wait(0.6)?;
        }
        // the counter runs down for a moment
        let mut last = None;
        if matches!(asked, Some(Asked::Window)) && !menu::is_open(b, &b.grab()?) {
            menu::open(b, self.v.tab())?; // the amount is read beside the menu
        }
        let after = b.wait_until(4.0, 0.4, |b, f| {
            let now = menu::is_open(b, f).then(|| loot_beside_menu(b, f, l)).flatten();
            let still = now.is_some() && now == last && now != before;
            last = now;
            Ok(now.filter(|_| still))
        })?;
        let paid = before.zip(after).map(|(a, b)| a - b);
        match paid {
            Some(paid) if paid > 0 => {
                let real = each.filter(|e| *e > 0 && paid % e == 0 && paid / e <= n + 11).map_or(n, |e| paid / e);
                self.total += real;
                b.stat(|s| s.walls += real as u32);
                say!("[WALL] {real} wall(s) upgraded, {} left: {}", l.name(), after.unwrap_or(0));
                if !self.paid.contains(&l) {
                    self.paid.push(l);
                }
                if after.zip(self.cheapest).is_some_and(|(have, least)| have < least) {
                    self.ready.retain(|x| *x != l); // used up
                }
                Ok(Outcome::Paid)
            }
            _ => {
                let f = b.grab()?;
                b.save_picture(&f, &format!("wall_{}_not_paid", l.name()));
                if before.is_some() && last == before {
                    say!("[WALL] The {} did not go down, these walls were not upgraded", l.name());
                } else {
                    say!("[WALL] Could not check the amount of {} afterwards: up to {n} wall(s), not counted", l.name());
                }
                self.give_up(l)
            }
        }
    }

    /// This resource is left alone for a while, and what is open is closed.
    fn give_up(&mut self, l: Loot) -> Res<Outcome> {
        let b = self.b;
        self.ready.retain(|x| *x != l);
        b.later(&self.v.timer(b, l), TRY_AGAIN);
        if !menu::is_open(b, &b.grab()?) {
            core3::actions::close_popups(b, 2)?;
        }
        Ok(Outcome::No)
    }
}
