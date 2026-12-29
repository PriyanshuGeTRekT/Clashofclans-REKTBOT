//! Upgrades through the game's own Build menu: buildings and heroes, laboratory, pets, hero equipment.
//! Each tab lists what can be upgraded; a row opens a window with a green button that shows the price.
use crate::menu::{self, Card, Choice, Tab};
use crate::window::{self, State};
use crate::{names, new_buildings, reading};
use core3::{say, Bot, Frame, Img, Res};
use regex_lite::Regex;
use std::sync::OnceLock;

const LOOK_EVERY: f64 = 1800.0;
const NEVER_IDLE: f64 = 300.0;
pub(crate) const MOST: i64 = 3; // upgrades started per look at a tab
const PAGES: usize = 6;
const PAGES_CHOSEN: usize = 16; // with only some upgrades chosen the whole list is looked through
const FORGET_AFTER: f64 = 12.0 * 3600.0;

/// Rows that could not be upgraded: not opened again for a while.
#[derive(Default)]
pub(crate) struct Skipped(Vec<(Img, f64)>);

pub(crate) fn skip(b: &Bot, look: &Img) {
    let until = b.now() + FORGET_AFTER;
    b.kept_own::<Skipped, _>(|s| s.0.push((look.clone(), until)));
}

fn is_skipped(b: &Bot, look: &Img) -> bool {
    let now = b.now();
    b.kept_own::<Skipped, _>(|s| {
        s.0.retain(|x| x.1 > now);
        s.0.iter().any(|(x, _)| x.d.len() == look.d.len() && x.d.iter().zip(&look.d).all(|(a, b)| a.abs_diff(*b) <= 6))
    })
}

/// Every account has its own timers, and other chosen upgrades are looked for at once.
fn timer(b: &Bot, tab: Tab) -> String {
    let cfg = b.cfg();
    let picked = tab.choice().map(|c| cfg.text(c.0)).unwrap_or_default();
    let only = if tab.has_builders() { cfg.text("AUTO_UPGRADE_ONLY") } else { String::new() };
    format!("upgrades {} {picked} {only}", tab.name())
}

fn tab_due(b: &Bot, tab: Tab) -> bool {
    b.cfg().on(tab.setting()) && b.due(&timer(b, tab))
}

fn look_again(b: &Bot, tab: Tab) {
    let never_idle = b.cfg().on("SMART_NEVER_IDLE");
    b.later(&timer(b, tab), if never_idle { NEVER_IDLE } else { LOOK_EVERY });
}

/// Is one of the home village's upgrade lists worth a look now?
pub fn due(b: &Bot) -> bool {
    [Tab::Builders, Tab::Lab, Tab::Pets, Tab::Equipment].iter().any(|t| tab_due(b, *t))
}

/// Look through the lists that are due. Call it on the home village; gives the number of upgrades started.
pub fn run(b: &Bot) -> Res<u32> {
    let cfg = b.cfg();
    let f = b.grab()?;
    let war = cfg.on("SMART_WAR_AWARE_HEROES") && war_is_on(&f);
    let mut started = builders(b, Tab::Builders, &f, "AUTO_UPGRADE_KEEP_BUILDERS", war)?;
    for tab in [Tab::Lab, Tab::Pets, Tab::Equipment] {
        if tab_due(b, tab) {
            started += run_tab(b, tab, None, war)?;
        }
    }
    Ok(started)
}

/// The same on the Builder Base.
pub fn run_builder_base(b: &Bot) -> Res<u32> {
    let mut started = builders(b, Tab::Master, &b.grab()?, "BB_KEEP_BUILDERS", false)?;
    if tab_due(b, Tab::StarLab) {
        started += run_tab(b, Tab::StarLab, None, false)?;
    }
    Ok(started)
}

fn builders(b: &Bot, tab: Tab, f: &Frame, keep: &str, war: bool) -> Res<u32> {
    if !tab_due(b, tab) {
        return Ok(0);
    }
    let keep = b.cfg().int(keep).max(0);
    let Some(free) = b.vision.builders_free(f) else {
        say!("[UPGRADE] {}: the number of free builders cannot be read", tab.name());
        b.later(&timer(b, tab), 120.0);
        return Ok(0);
    };
    let usable = (free - keep).max(0);
    say!("[UPGRADE] {}: {free} free, {keep} kept free, {usable} to use", tab.name());
    if usable == 0 {
        look_again(b, tab);
        return Ok(0);
    }
    run_tab(b, tab, Some((free, keep)), war)
}

/// A countdown under the war button: preparation or battle day.
fn war_is_on(f: &Frame) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"(?i)\d+\s*[dhm]\b").expect("fixed pattern"));
    r.is_match(&reading::words(f, (0, 500, 220, 660), 11))
}

/// One look through one tab.
struct Look<'a> {
    b: &'a Bot,
    tab: Tab,
    choice: Choice,
    /// free builders at the start
    free: Option<i64>,
    war: bool,
    order: String,
}

enum Tried {
    Started,
    No,
    /// the result is not certain: nothing more is tapped on this tab
    Unsure(&'static str),
}

/// `builders`: (free now, to keep free); the laboratory and the pets show their one slot in the menu.
fn run_tab(b: &Bot, tab: Tab, mut builders: Option<(i64, i64)>, war: bool) -> Res<u32> {
    let cfg = b.cfg();
    look_again(b, tab);
    let mut done = 0;
    let left = |done: i64, builders: Option<(i64, i64)>| builders.map_or(MOST, |(free, keep)| (free - keep).min(MOST)).min(MOST - done);
    // count again after everything that may have taken a builder (a new wall does not)
    let recount = |builders: &mut Option<(i64, i64)>, started: i64| -> Res<()> {
        if let Some((free, _)) = builders.as_mut().filter(|_| started > 0) {
            menu::close(b)?;
            *free = b.vision.builders_free(&b.grab()?).unwrap_or(*free - started);
        }
        Ok(())
    };
    if tab.has_builders() && cfg.on("PLACE_NEW_BUILDINGS") {
        done = new_buildings::place(b, tab, left(0, builders))?;
        recount(&mut builders, done)?;
    }
    let order = cfg.text("SMART_UPGRADE_ORDER");
    let choice = Choice::new(&cfg, tab);
    let first = match order.as_str() {
        "heroes" if tab == Tab::Builders => choice.first(names::HEROES),
        "townhall" if tab == Tab::Builders => choice.first(&["Town Hall"]),
        _ => vec![],
    };
    let mut rounds = vec![choice.clone()];
    if !first.is_empty() {
        say!("[UPGRADE] {}: looking for {} first", tab.name(), first.join(", "));
        rounds.insert(0, choice.only(first));
    }
    for choice in rounds {
        let most = left(done, builders);
        if most <= 0 {
            break;
        }
        let look = Look { b, tab, choice, free: builders.map(|x| x.0), war, order: order.clone() };
        let n = look.through(most)?;
        done += n;
        recount(&mut builders, n)?;
    }
    menu::close(b)?;
    Ok(done.max(0) as u32)
}

impl Look<'_> {
    fn say(&self, text: impl std::fmt::Display) {
        say!("[UPGRADE] {}: {text}", self.tab.name());
    }

    fn through(&self, most: i64) -> Res<i64> {
        let b = self.b;
        let Some(mut f) = menu::open(b, self.tab)? else { return Ok(0) };
        if !self.tab.has_builders() && self.tab != Tab::Equipment && self.tab.free(&f) == Some(0) {
            self.say("nothing free");
            return Ok(0);
        }
        // one laboratory, one pet house; equipment is done at once, one per look is enough
        let most = if self.tab.has_builders() { most } else { 1 };
        let pages = if self.choice.is_limited() { PAGES_CHOSEN } else { PAGES };
        let (mut started, mut page) = (0, 0);
        let mut tried: Vec<(usize, i32)> = vec![]; // some rows are animated and never look the same twice
        while started < most {
            let row = self.ordered(&f).into_iter().find(|c| {
                !tried.contains(&(page, c.top / 20)) && c.affordable(&f)
                    && !(self.tab.has_builders() && menu::is_new(&f, *c)) // a tap would start placing it
                    && !is_skipped(b, &c.look(&f)) && self.choice.allows(b, &f, *c)
            });
            let Some(card) = row else {
                if page >= pages {
                    break;
                }
                let (next, moved) = menu::scroll(b, &f)?;
                if !moved {
                    break;
                }
                f = next;
                page += 1;
                continue;
            };
            tried.push((page, card.top / 20));
            match self.try_card(&f, card, started)? {
                Tried::Started => started += 1,
                Tried::No => {}
                Tried::Unsure(why) => {
                    self.say(format_args!("no more upgrades on this look: {why}"));
                    break;
                }
            }
            if started >= most {
                break;
            }
            // the window took the menu with it: back to the same page
            let Some(top) = menu::open(b, self.tab)? else { return Ok(started) };
            f = top;
            for _ in 0..page {
                let (next, moved) = menu::scroll(b, &f)?;
                f = next;
                if !moved {
                    break;
                }
            }
        }
        if started == 0 {
            self.say("no affordable upgrade found");
        }
        Ok(started)
    }

    fn ordered(&self, f: &Frame) -> Vec<Card> {
        let mut cards = menu::cards(f);
        if self.order == "cheapest" || self.order == "priciest" {
            // rows whose price can't be read come last
            cards.sort_by_cached_key(|c| match c.price(f) {
                Some(p) if self.order == "cheapest" => p,
                Some(p) => -p,
                None => i64::MAX,
            });
        }
        cards
    }

    fn try_card(&self, f: &Frame, card: Card, started: i64) -> Res<Tried> {
        let b = self.b;
        let look = card.look(f);
        b.tap(card.middle())?;
        b.wait(1.2)?;
        let mut w = b.grab()?;
        if !window::is_open(b, &w) {
            b.wait(0.6)?;
            w = b.grab()?;
        }
        if !window::is_open(b, &w) {
            // without a free builder the row only selects the building
            self.say(format_args!("row at y={} opened no upgrade window", card.top));
            b.tap_away()?;
            b.wait(0.5)?;
            return Ok(Tried::No);
        }
        if self.war && self.tab.has_builders() {
            let title = window::title(&w).to_lowercase();
            if ["king", "queen", "warden", "champion", "prince", "duke"].iter().any(|h| title.contains(h)) {
                say!("[SMART] War is on: leaving this hero upgrade for after the war");
                window::close(b)?;
                return Ok(Tried::No);
            }
        }
        if self.choice.is_limited() {
            let row = card.title(f);
            let mut fits = self.choice.fits_window(&window::title(&w), &row);
            if fits.is_none() {
                b.wait(0.8)?; // the title can still be on its way in
                w = b.grab()?;
                fits = self.choice.fits_window(&window::title(&w), &row);
            }
            if fits.is_none() {
                self.say("the title of the upgrade window cannot be read, closing it");
                b.save_picture(&w, "upgrade_title");
            }
            if fits != Some(true) {
                window::close(b)?;
                return Ok(Tried::No);
            }
        }
        if self.tab.has_builders() {
            self.start_building(&w, card, &look, started)
        } else {
            self.start_checked(&w, &look)
        }
    }

    fn start_building(&self, w: &Frame, card: Card, look: &Img, started: i64) -> Res<Tried> {
        let b = self.b;
        let Some(at) = window::confirm_button(b, w) else {
            skip(b, look); // the crafting station, the highest level, ...
            b.save_picture(w, "upgrade_skip");
            window::leave(b, &format!("{}: row at y={} has no Confirm that can be paid", self.tab.name(), card.top))?;
            return Ok(Tried::No);
        };
        b.tap(at)?;
        b.wait(1.5)?;
        let after = b.grab()?;
        if window::is_open(b, &after) {
            // a question for gems or missing loot: never answered
            b.save_picture(&after, "upgrade_stuck");
            window::leave(b, &format!("{}: the Confirm did not go through", self.tab.name()))?;
            return Ok(Tried::No);
        }
        menu::close(b)?;
        b.wait(0.8)?;
        // proof: one free builder less
        if let (Some(before), Some(now)) = (self.free.map(|n| n - started), b.vision.builders_free(&b.grab()?)) {
            if now >= before {
                skip(b, look);
                self.say(format_args!("the counter did not drop ({before} -> {now}), upgrade not started"));
                return Ok(Tried::No);
            }
        }
        self.say("upgrade started");
        Ok(Tried::Started)
    }

    /// Laboratory, pets, equipment: the window has to say in words that it is for sale, and one tap is all it gets.
    fn start_checked(&self, w: &Frame, look: &Img) -> Res<Tried> {
        let b = self.b;
        let before = window::status(w);
        if before.state != State::Available {
            skip(b, look);
            self.say(format_args!("{:?}: {}; no confirmation tapped", before.state, before.detail));
            window::close(b)?;
            return Ok(match before.state {
                State::Unknown => Tried::Unsure("the window cannot be read"),
                State::Running => Tried::Unsure("one is running"),
                _ => Tried::No,
            });
        }
        let Some(at) = window::confirm_button(b, w) else {
            skip(b, look);
            b.save_picture(w, "upgrade_skip");
            window::leave(b, &format!("{}: no Confirm that can be paid", self.tab.name()))?;
            return Ok(Tried::No);
        };
        b.tap(at)?;
        b.wait(1.5)?;
        let after = b.grab()?;
        let status = window::status(&after);
        let mut proof = status.shows_start_after(&before);
        if !proof && !window::is_open(b, &after) && self.tab != Tab::Equipment {
            // the window is gone and the slot is taken: as good as words
            proof = menu::open(b, self.tab)?.and_then(|f| self.tab.free(&f)) == Some(0);
        }
        if !proof {
            b.save_picture(&after, "upgrade_unverified");
        } else {
            self.say(format_args!("upgrade started: {}", status.detail));
        }
        window::close(b)?;
        menu::close(b)?;
        Ok(if proof { Tried::Started } else { Tried::Unsure("the last one could not be confirmed") })
    }
}
