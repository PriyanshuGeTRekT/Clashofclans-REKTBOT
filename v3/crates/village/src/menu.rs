//! The Build menu: a list on the right side of the screen, one tab each for builders, laboratory, hero equipment and pets.
//! Running upgrades come first (green), then what can be upgraded (brown cards).
use crate::names::{self, Groups};
use crate::reading::{self, changed, small, Loot};
use core3::{say, Area, Bot, Config, Frame, Img, Pt, Res};
use imgproc::{hsv, resize, Interp};

const BUILD: Pt = (1495, 800);
const CLOSE: Pt = (1572, 28);
const CLOSE_AREA: Area = (1540, 5, 1600, 55);
pub const LIST: Area = (1175, 60, 1598, 800);
/// Left edge inside the cards: brown when it can be upgraded, green while it runs.
const EDGE: usize = 1183;
const PRICE_X: (i32, i32) = (1380, 1562);
const SCROLL: (i32, i32, i32, i32, i32) = (1385, 700, 1385, 380, 500);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Builders,
    Lab,
    Equipment,
    Pets,
    /// Builder Base: buildings, heroes and walls
    Master,
    StarLab,
}

impl Tab {
    pub fn at(self) -> Pt {
        (match self {
            Tab::Builders => 1222,
            Tab::Lab => 1330,
            Tab::Equipment => 1440,
            Tab::Pets => 1547,
            Tab::Master => 1275,
            Tab::StarLab => 1493,
        }, 850)
    }

    /// Setting that switches the upgrades of this tab on.
    pub fn setting(self) -> &'static str {
        match self {
            Tab::Builders => "AUTO_UPGRADE_BUILDINGS",
            Tab::Lab => "AUTO_UPGRADE_LAB",
            Tab::Equipment => "AUTO_UPGRADE_EQUIPMENT",
            Tab::Pets => "AUTO_UPGRADE_PETS",
            Tab::Master => "BB_AUTO_UPGRADE",
            Tab::StarLab => "BB_AUTO_LAB",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::Builders => "builders",
            Tab::Lab => "lab",
            Tab::Equipment => "equipment",
            Tab::Pets => "pets",
            Tab::Master => "bb_builders",
            Tab::StarLab => "bb_lab",
        }
    }

    /// (setting with the chosen names, the names of this tab)
    pub fn choice(self) -> Option<(&'static str, Groups)> {
        match self {
            Tab::Builders => Some(("UPGRADE_PICK_BUILDINGS", names::BUILDINGS)),
            Tab::Lab => Some(("UPGRADE_PICK_LAB", names::RESEARCH)),
            Tab::Equipment => Some(("UPGRADE_PICK_EQUIPMENT", names::EQUIPMENT)),
            Tab::Pets => Some(("UPGRADE_PICK_PETS", names::PETS)),
            Tab::Master | Tab::StarLab => None,
        }
    }

    pub fn has_builders(self) -> bool {
        matches!(self, Tab::Builders | Tab::Master)
    }

    /// Is this the open tab? It is brighter than the others.
    pub fn is_shown(self, f: &Frame) -> bool {
        let edges = [1180, 1284, 1391, 1498].map(|x| f.crop((x, 866, x + 12, 893)).mean());
        match self {
            Tab::Master => edges[0] - edges[3] >= 20.0,
            Tab::StarLab => edges[0] - edges[3] < 20.0,
            _ => {
                let i = match self { Tab::Builders => 0, Tab::Lab => 1, Tab::Equipment => 2, _ => 3 };
                (0..4).all(|n| n == i || edges[i] - edges[n] >= 20.0)
            }
        }
    }

    /// The free ones of "0/1" under the tab.
    pub fn free(self, f: &Frame) -> Option<i64> {
        (self != Tab::Equipment).then(|| reading::free_of(f, (self.at().0 - 45, 846, self.at().0 + 45, 880))).flatten()
    }
}

/// Is the menu there, and nothing on top of it? A window darkens it.
pub fn is_open(b: &Bot, f: &Frame) -> bool {
    let Some(t) = b.vision.get("upgrade_menu_close") else { return false };
    f.best(&t.img, CLOSE_AREA).is_some_and(|h| h.score >= 0.8 && f.grey().crop(h.area()).mean() >= 0.8 * t.img.mean())
}

/// Open the menu on a tab. None when it does not open.
///
/// Nothing is tapped before the menu is seen: without it the bag with the magic items and the crate lie exactly where the
/// tabs are, and a menu that takes a moment longer sent the bot in there.
pub fn open(b: &Bot, tab: Tab) -> Res<Option<Frame>> {
    let mut f = b.grab()?;
    for _ in 0..2 {
        if is_open(b, &f) {
            break;
        }
        if !b.vision.is_home(&f) {
            core3::actions::close_popups(b, 2)?;
        }
        b.tap(BUILD)?;
        b.wait(0.5)?;
        match b.wait_until(4.0, 0.4, |b, f| Ok(is_open(b, f).then_some(())))? {
            Some(()) => f = b.grab()?,
            // something lies over the village: its red X, never its Okay
            None if core3::actions::close_popups(b, 2)?.is_some() => f = b.grab()?,
            None => break,
        }
    }
    for _ in 0..3 {
        if !is_open(b, &f) {
            break;
        }
        if tab.is_shown(&f) {
            return Ok(Some(f));
        }
        b.tap(tab.at())?;
        b.wait(0.8)?;
        f = b.grab()?;
    }
    if is_open(b, &f) && tab.is_shown(&f) {
        return Ok(Some(f));
    }
    say!("[UPGRADE] The Build menu did not open on the tab for {}", tab.name());
    close(b)?;
    Ok(None)
}

pub fn close(b: &Bot) -> Res<()> {
    for _ in 0..3 {
        if !is_open(b, &b.grab()?) {
            break;
        }
        b.tap(CLOSE)?;
        b.wait(0.7)?;
    }
    Ok(())
}

/// One row of the list, from its upper to its lower edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Card {
    pub top: i32,
    pub bottom: i32,
}

impl Card {
    fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn middle(self) -> Pt {
        ((LIST.0 + LIST.2) / 2, (self.top + self.bottom) / 2)
    }

    pub fn price_area(self) -> Area {
        (PRICE_X.0, self.top + self.height() / 2 - 3, PRICE_X.1, self.bottom - 1)
    }

    pub fn price(self, f: &Frame) -> Option<i64> {
        reading::price(f, self.price_area())
    }

    pub fn affordable(self, f: &Frame) -> bool {
        !reading::is_red(f, (1400, self.top + self.height() / 3, 1570, self.bottom))
    }

    pub fn loot(self, f: &Frame) -> Option<Loot> {
        reading::icon(f, (PRICE_X.1, self.top + self.height() / 2, PRICE_X.1 + 30, self.bottom - 2), 20, true)
    }

    pub fn title(self, f: &Frame) -> String {
        let img = reading::bright(f, (1238, self.top + 2, 1470, self.top + self.height() / 2 + 4), 200, 80, 3.0, 12);
        if img.is_empty() {
            return String::new();
        }
        // as one line; that finds nothing in some short names (Golem, Minion): then as one word
        let text = core3::ocr::text(&img, 7, &[]);
        let ink = img.d.iter().filter(|v| **v < 128).count();
        if text.is_empty() && ink > 1800 { core3::ocr::text(&img, 8, &[]) } else { text }
    }

    /// A small picture of name and price: the same row has the same one.
    pub fn look(self, f: &Frame) -> Img {
        resize(&f.grey().crop((1240, self.top, 1460, self.bottom)), 32, 8, Interp::Linear)
    }
}

/// The brown cards on the screen, top to bottom.
pub fn cards(f: &Frame) -> Vec<Card> {
    let (mut out, mut start) = (vec![], None);
    for y in LIST.1..=LIST.3 {
        let brown = y < LIST.3 && {
            let p = f.px(EDGE, y as usize);
            let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
            r > 100 && r > b + 25 && !(g > r + 30 && g > b + 30)
        };
        match (brown, start) {
            (true, None) => start = Some(y),
            (false, Some(top)) => {
                if y - top >= 40 {
                    out.push(Card { top, bottom: y });
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Did the list stay where it was? A clock or a picture in a row may move.
pub fn same_page(a: &Frame, b: &Frame, tolerance: f64) -> bool {
    changed(&small(a, LIST), &small(b, LIST)) < tolerance
}

/// Wait until the list stands still, then give that screen.
pub fn settled(b: &Bot) -> Res<Frame> {
    b.wait(0.3)?;
    let mut last = b.grab()?;
    for _ in 0..8 {
        b.wait(0.25)?;
        let f = b.grab()?;
        if same_page(&last, &f, 0.01) {
            return Ok(f);
        }
        last = f;
    }
    Ok(last)
}

/// The next rows. The second value is false when the list did not move: this is its end.
pub fn scroll(b: &Bot, before: &Frame) -> Res<(Frame, bool)> {
    for _ in 0..2 {
        // one swipe can get lost
        b.swipe(SCROLL)?;
        let f = settled(b)?;
        if !same_page(before, &f, 0.06) {
            return Ok((f, true));
        }
    }
    Ok((b.grab()?, false))
}

/// What the user chose for a tab: ticked names and words typed under "Only upgrade these".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    known: Vec<&'static str>,
    ticked: Vec<String>,
    typed: Vec<String>,
    min_price: i64,
    pictures: bool,
}

/// What the text of a row or window says about the choice.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Chosen,
    /// another upgrade, by its name in the list
    Other(String),
    Unknown,
}

impl Choice {
    pub fn new(cfg: &Config, tab: Tab) -> Choice {
        let known = tab.choice().map(|c| names::all(c.1)).unwrap_or_default();
        let ticked = tab.choice().map(|c| names::wanted(&known, &cfg.names(c.0))).unwrap_or_default();
        let (typed, min_price) = if tab.has_builders() { (cfg.names("AUTO_UPGRADE_ONLY"), cfg.int("AUTO_UPGRADE_MIN_COST")) } else { (vec![], 0) };
        Choice { known, ticked, typed, min_price, pictures: matches!(tab, Tab::Pets | Tab::Equipment) }
    }

    /// The same, but for these names alone.
    pub fn only(&self, names: Vec<String>) -> Choice {
        Choice { ticked: names, typed: vec![], ..self.clone() }
    }

    pub fn is_limited(&self) -> bool {
        !self.ticked.is_empty() || !self.typed.is_empty()
    }

    /// The names out of `first` that were chosen, all of them when nothing was.
    pub fn first(&self, first: &[&str]) -> Vec<String> {
        let mut words = self.ticked.clone();
        words.extend(self.typed.iter().cloned());
        let chosen = names::wanted(&self.known, &words);
        first.iter().filter(|n| chosen.is_empty() || chosen.iter().any(|c| c == *n)).map(|n| n.to_string()).collect()
    }

    pub fn said(&self, text: &str) -> Said {
        let mut known: Vec<&str> = self.known.clone();
        known.extend(self.ticked.iter().map(String::as_str).filter(|t| !self.known.contains(t)));
        let name = if self.ticked.is_empty() { None } else { names::identify(text, &known, self.pictures) };
        match name {
            Some(n) if self.ticked.contains(&n) => Said::Chosen,
            _ if names::mentions(text, &self.typed) => Said::Chosen,
            Some(n) => Said::Other(n),
            None => Said::Unknown,
        }
    }

    /// May this row be opened? What can't be read is left alone.
    pub fn allows(&self, b: &Bot, f: &Frame, c: Card) -> bool {
        if self.is_limited() {
            let title = c.title(f);
            if title.is_empty() {
                once(b, "no title", "The name of an upgrade cannot be read (Tesseract missing?): with only some upgrades chosen, \
                                     such a row is left alone");
                return false;
            }
            let said = self.said(&title);
            if said != Said::Chosen {
                let l = names::letters(&title);
                if !self.ticked.is_empty() && said == Said::Unknown && l.len() > 2 && !l.starts_with("wall") {
                    once(b, &l, &format!("\"{title}\" is not a name I know, so it is left alone. To have it upgraded, type its name \
                                          under \"Other names\" of the list"));
                }
                return false;
            }
        }
        // heroes and dark buildings cost far less: the least price is for gold and elixir
        self.min_price <= 0 || c.loot(f) == Some(Loot::Dark) || c.price(f).is_some_and(|p| p >= self.min_price)
    }

    /// Does the window that opened belong to a chosen upgrade? The list can still move when a row is tapped, so the title of
    /// the window decides. None: it says neither.
    pub fn fits_window(&self, title: &str, row: &str) -> Option<bool> {
        if self.ticked.is_empty() {
            return Some(true);
        }
        let row = match self.said(row) {
            Said::Other(n) => Some(n),
            _ => names::identify(row, &self.known, self.pictures),
        };
        for line in title.lines() {
            match self.said(line) {
                Said::Chosen => return Some(true),
                Said::Other(n) => {
                    say!("[SMART] The window that opened is for {n}, which is not chosen: closing it");
                    return Some(false);
                }
                Said::Unknown if row.as_ref().is_some_and(|r| names::mentions(line, std::slice::from_ref(r))) => return Some(true),
                Said::Unknown => {}
            }
        }
        // the Crafting Station shows the name of a crafted defense, and a name the user typed in may be written
        // differently in the window: these go by their row
        if row.is_none_or(|r| r == "Crafting Station") { Some(true) } else { None }
    }
}

/// Say something once per run of the bot.
pub fn once(b: &Bot, key: &str, text: &str) {
    #[derive(Default)]
    struct Told(Vec<String>);
    if b.kept::<Told, _>(|t| !t.0.iter().any(|k| k == key) && { t.0.push(key.into()); true }) {
        say!("[SMART] {text}");
    }
}

/// The word "New" and the name in light green: a building that is not placed yet.
pub fn is_new(f: &Frame, c: Card) -> bool {
    let h = hsv(&f.crop((1242, c.top, 1395, c.bottom)));
    h.d.chunks_exact(3).filter(|p| (33..=52).contains(&p[0]) && p[1] > 120 && p[2] > 190).count() >= 250
}
