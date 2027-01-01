//! A battle on the Builder Base, both stages. The cards are not told apart: every slot is tapped and then a drop point;
//! empty and fallen cards ignore it. Afterwards the bar is watched for cards that still hold troops.
use crate::builder::{status, COUNTDOWN};
use crate::reading::share;
use core3::freeze::Freeze;
use core3::{lost, say, Area, Bot, Frame, Img, Pt, Res};
use imgproc::{gray, hsv, in_range, outer_boxes};

const FIGHT: Pt = (104, 800);
const HERO: Pt = (160, 795);
const CARD_Y: i32 = 795;
const SURRENDER: Area = (0, 520, 620, 800);
const QUESTION: Area = (450, 450, 1150, 800);
const END: Area = (600, 700, 1000, 820);
const DAMAGE: Area = (1320, 600, 1590, 700);

const HERO_EVERY: f64 = 12.0; // more often the game only says that the ability has to wait
const TROOPS_EVERY: f64 = 9.0;
const LONGEST: f64 = 420.0; // two stages of three minutes and the loading
const FAST_ROUNDS: usize = 4;
const ROUNDS: usize = 8; // the slow ones are for reinforcements that come late
const STUCK: f64 = 45.0; // "Overall Damage" stands still: every troop is dead though the game counts one
const STUCK_AFTER_HERO: f64 = 20.0;

type Line = (Pt, Pt);

/// Where a stage can be deployed, seen fully zoomed out.
struct Ground {
    /// outside the red line
    line: Line,
    /// the same at the zoom the game starts with, for when zooming out failed
    line_near: Line,
    /// between the red line and the edge of the map; not at the lower left, the Boost buttons are there at first
    around: [Pt; 4],
    /// a base close to the edge leaves no room on one side: more places, for cards the game refused
    spare: &'static [Pt],
    /// (scale, x, y) from the near view to the far one
    step: (f64, f64, f64),
}

const STAGES: [Ground; 2] = [
    Ground {
        line: ((386, 327), (556, 216)),
        line_near: ((360, 285), (590, 136)),
        around: [(267, 460), (470, 262), (1013, 287), (1173, 463)],
        spare: &[(1235, 462), (900, 200), (1120, 590), (700, 150), (960, 660), (200, 460)],
        step: (0.742, 119.0, 115.5),
    },
    Ground {
        line: ((1238, 523), (1397, 395)),
        line_near: ((1290, 530), (1465, 390)),
        around: [(387, 487), (547, 313), (1053, 313), (1213, 487)],
        spare: &[(1290, 480), (930, 235), (1150, 570), (310, 475), (1010, 640), (670, 235), (450, 570), (590, 640), (800, 170)],
        step: (0.912, 61.5, 39.6),
    },
];

fn slots() -> impl Iterator<Item = i32> {
    (0..10).map(|i| 304 + (126.4 * i as f64).round() as i32)
}

fn along(line: Line, n: usize) -> Vec<Pt> {
    let ((x1, y1), (x2, y2)) = line;
    (0..n).map(|i| {
        let t = (i as f64 + 0.5) / n as f64;
        (x1 + ((x2 - x1) as f64 * t) as i32 + fastrand::i32(-4..=4), y1 + ((y2 - y1) as f64 * t) as i32 + fastrand::i32(-3..=3))
    }).collect()
}

/// The troop bar of a battle.
pub struct Bar {
    bar: Img,
}

const BAR_TOP: i32 = 730;

impl Bar {
    pub fn read(f: &Frame) -> Bar {
        Bar { bar: hsv(&f.crop((0, BAR_TOP, 1600, 900))) }
    }

    fn part(&self, a: Area) -> Img {
        self.bar.crop((a.0, a.1 - BAR_TOP, a.2, a.3 - BAR_TOP))
    }

    /// The troops of this card are on the field: it is green, or carries the full green ribbon of an ability, which an
    /// icon can hide the green behind. The small badge of a waiting card is not that ribbon.
    fn is_deployed(&self, x: i32) -> bool {
        // the ribbon is the troop's health: what is lost shows dark green on a card that is ready, grey on others
        share(&self.part((x + 20, 758, x + 40, 775)), |p| (36..=50).contains(&p[0]) && p[1] > 100 && p[2] > 30 && p[2] < 115) > 0.6
            || share(&self.part((x - 43, 758, x + 43, 775)), |p| (35..=55).contains(&p[0]) && p[1] > 120 && p[2] > 35) > 0.85
            || share(&self.part((x - 49, 770, x - 42, 815)), |p| (36..=48).contains(&p[0]) && p[1] > 140 && p[1] < 200 && p[2] > 165 && p[2] < 215) > 0.8
    }

    /// A blue card can hold troops after its badge is gone. Blue ground in an empty slot has no edge.
    fn is_blue(&self, x: i32) -> bool {
        let blue = |p: &[u8]| (100..=120).contains(&p[0]) && p[1] > 130 && p[2] > 200;
        if share(&self.part((x - 49, 770, x - 42, 815)), blue) > 0.8 && share(&self.part((x - 60, 770, x - 55, 815)), blue) < 0.3 {
            return true;
        }
        // the picture of some troops covers that strip, the head with the number stays clear
        share(&self.part((x - 43, 742, x - 7, 763)), blue) > 0.8 && share(&self.part((x - 60, 742, x - 55, 763)), |p| p[2] < 100) > 0.65
    }

    /// Middle of every card that still holds troops, the hero's too: they show a green swap badge or are blue.
    pub fn waiting(&self) -> Vec<i32> {
        std::iter::once(HERO.0).chain(slots()).filter(|&x| {
            !self.is_deployed(x) && (self.is_blue(x)
                || share(&self.part((x + 8, 842, x + 52, 878)), |p| (35..=85).contains(&p[0]) && p[1] > 120 && p[2] > 150) >= 0.18)
        }).collect()
    }

    pub fn deployed(&self) -> Vec<i32> {
        slots().filter(|x| self.is_deployed(*x)).collect()
    }

    /// The white "x5" of a card. None when it can't be read, which does not mean that nothing is left.
    pub fn count(&self, b: &Bot, x: i32) -> Option<u32> {
        let mask = in_range(&self.part((x + 2, 733, x + 50, 770)), &[0, 0, 200], &[180, 65, 255]);
        // the x is lower than the digits, the frame of the chosen card higher
        let mut boxes: Vec<_> = outer_boxes(&mask).into_iter().filter(|r| (16..=31).contains(&r.h) && (3..=25).contains(&r.w)).collect();
        let tallest = boxes.iter().map(|r| r.h).max()?;
        boxes.retain(|r| r.h as f64 >= tallest as f64 * 0.92);
        boxes.sort_by_key(|r| r.x);
        if boxes.len() > 2 {
            return None;
        }
        let text: Option<String> = boxes.iter().map(|r| b.vision.digit_battle(&mask.crop_rect(*r).border(4, 0))).collect();
        text?.parse().ok().filter(|n| (1..=20).contains(n))
    }
}

/// Surrender or End Battle: only there while a battle runs.
pub fn surrender_button(b: &Bot, f: &Frame) -> Option<Pt> {
    ["bb_surrender_btn", "bb_end_battle_btn"].iter().find_map(|k| b.vision.find(f, k, 0.8, SURRENDER))
}

struct Battle<'a> {
    b: &'a Bot,
    stage: usize,
    /// places to drop refused cards, the best first: shared by all cards, one that took a troop moves to the front
    places: Vec<Pt>,
    around: bool,
    /// first use of the troops' abilities after a stage was deployed, 0: never
    ability_after: f64,
    ability_at: Option<f64>,
}

/// One battle, from the Battle button to the village. `quick`: one troop, then surrender.
pub(crate) fn fight(b: &Bot) -> Res<()> {
    let cfg = b.cfg();
    status(b, "Finding battle");
    b.tap(FIGHT)?;
    let Some(find) = b.wait_for("bb_find_now", 0.8, (1000, 520, 1380, 660), 6.0, 0.5)? else {
        return lost("[BB] \"Find Now!\" not found");
    };
    b.tap(find)?;
    if b.wait_for("bb_battle_starts_label", 0.75, COUNTDOWN, 60.0, 1.0)?.is_none() {
        return lost("[BB] The battle did not load within 60 s");
    }
    b.wait(1.0)?;
    if cfg.on("BB_QUICK_SURRENDER") && quick(b)? {
        return Ok(());
    }
    let ability_after = cfg.num("BB_TROOP_ABILITY_SECONDS").max(0.0);
    let around = cfg.text("BB_DEPLOY") == "around";
    Battle { b, stage: 0, places: vec![], around, ability_after, ability_at: None }.play()
}

/// False when there was no Surrender button: then the battle is played.
fn quick(b: &Bot) -> Res<bool> {
    let far = core3::zoom::out(b)?;
    b.wait(0.6)?;
    let ground = &STAGES[0];
    let mut spots = along(if far { ground.line } else { ground.line_near }, 5);
    if far {
        spots.extend(ground.around);
    }
    let card = 304;
    let mut placed = false;
    for at in spots {
        b.tap((card, CARD_Y))?;
        b.wait(0.3)?;
        b.tap(at)?;
        b.wait(0.8)?;
        placed = !Bar::read(&b.grab()?).waiting().contains(&card);
        if placed {
            break;
        }
    }
    say!("[BB] Quick battle: {}", if placed { "one troop dropped, surrendering" } else { "the troop could not be placed, surrendering anyway" });
    b.wait(0.5)?;
    if !surrender(b)? {
        say!("[BB] Surrender button not found, playing the battle instead");
        return Ok(false);
    }
    let Some(home) = b.wait_for("bb_return_home", 0.8, END, 30.0, 1.0)? else {
        return lost("[BB] End screen not found after surrendering");
    };
    say!("[BB] Battle surrendered");
    leave(b, home)?;
    Ok(true)
}

fn leave(b: &Bot, button: Pt) -> Res<()> {
    b.tap(button)?;
    b.wait(4.0)?;
    crate::builder::close_bonus(b, &b.grab()?)
}

fn surrender(b: &Bot) -> Res<bool> {
    let Some(at) = b.wait_until(5.0, 0.5, |b, f| Ok(surrender_button(b, f)))? else { return Ok(false) };
    b.tap(at)?;
    b.wait(0.5)?;
    let okay = b.wait_until(5.0, 0.5, |b, f| Ok(["okay_button", "bb_okay"].iter().find_map(|k| b.vision.find(f, k, 0.8, QUESTION))))?;
    if let Some(at) = okay {
        b.tap(at)?;
    }
    Ok(true)
}

impl Battle<'_> {
    fn deploy(&mut self, stage: usize) -> Res<()> {
        let b = self.b;
        let far = core3::zoom::out(b)?;
        b.wait(0.6)?;
        self.stage = stage;
        let ground = &STAGES[stage - 1];
        let line = if far { ground.line } else { ground.line_near };
        let mut spots: Vec<Pt> = ground.around.iter().chain(ground.spare).copied().collect();
        if !far {
            let (s, dx, dy) = ground.step;
            spots = spots.iter().map(|p| (((p.0 as f64 - dx) / s).round() as i32, ((p.1 as f64 - dy) / s).round() as i32))
                .filter(|p| p.0 > 230 && p.0 < 1540 && p.1 > 120 && p.1 < 690).collect();
        }
        self.places = along(line, 3);
        self.places.extend(spots);
        let drops = if far && self.around {
            say!("[BB] Deploying stage {stage} around the base");
            ground.around.iter().cycle().take(11).map(|p| (p.0 + fastrand::i32(-14..=14), p.1 + fastrand::i32(-10..=10))).collect()
        } else {
            say!("[BB] Deploying stage {stage}");
            along(line, 11)
        };
        for (card, at) in std::iter::once(HERO.0).chain(slots()).zip(drops) {
            b.tap((card, CARD_Y))?;
            b.wait(0.25)?;
            b.tap(at)?;
            b.wait(0.3)?;
        }
        self.ability_at = (self.ability_after > 0.0).then(|| b.now() + self.ability_after);
        Ok(())
    }

    fn play(&mut self) -> Res<()> {
        let b = self.b;
        status(b, "Stage 1");
        self.deploy(1)?;
        let start = b.now();
        let (mut hero_at, mut leftover_at, mut rounds) = (start + HERO_EVERY, start + 1.0, 0);
        let mut freeze = Freeze::default();
        let mut damage: Option<Img> = None;
        let (mut changed_at, mut hero_again, mut ended, mut began) = (start, false, false, false);
        while b.now() - start < LONGEST {
            b.only_pause()?;
            let f = b.grab()?;
            let now = b.now();
            let shown = gray(&f.crop(DAMAGE));
            if damage.as_ref().is_none_or(|old| old.absdiff(&shown).mean() > 5.0) {
                changed_at = now;
            }
            damage = Some(shown);
            if freeze.frozen(f.grey(), now) {
                return lost("[BB] Game frozen for 45 s (no screen change)");
            }
            if let Some(home) = b.vision.find(&f, "bb_return_home", 0.8, END) {
                say!("[BB] Battle finished after {:.0} s", now - start);
                return leave(b, home);
            }
            let countdown = b.vision.find(&f, "bb_battle_starts_label", 0.75, COUNTDOWN).is_some();
            if self.stage == 1 && countdown && began {
                b.wait(1.0)?;
                status(b, "Stage 2");
                self.deploy(2)?;
                (hero_at, leftover_at, rounds) = (b.now() + HERO_EVERY, b.now() + 1.0, 0);
                (changed_at, hero_again) = (b.now(), false);
                continue;
            }
            began |= self.stage == 1 && !countdown;
            let bar = Bar::read(&f);
            let left = if ended { vec![] } else { bar.waiting() };
            // a card that never goes in must not keep the battle from being seen as stuck
            let waiting: &[i32] = if rounds < ROUNDS { &left } else { &[] };
            if countdown {
                (changed_at, hero_again) = (now, false);
            } else if !ended && waiting.is_empty() {
                let still = now - changed_at;
                if !hero_again && still >= STUCK {
                    say!("[BB] Nothing has changed for {still:.0} s: dropping the hero again");
                    b.tap(HERO)?;
                    b.wait(0.3)?;
                    b.tap(self.places[0])?;
                    (hero_again, changed_at) = (true, b.now());
                } else if hero_again && still >= STUCK_AFTER_HERO {
                    say!("[BB] Still nothing changing: ending the battle instead of waiting for the timer");
                    ended = surrender(b)?;
                    (hero_again, changed_at) = (ended, b.now());
                }
            }
            if !waiting.is_empty() && now >= leftover_at {
                self.drop_leftovers(waiting)?;
                rounds += 1;
                if rounds == ROUNDS {
                    b.save_picture(&b.grab()?, "bb_unplayed");
                }
                leftover_at = b.now() + if rounds < FAST_ROUNDS { 1.0 } else { 6.0 };
                continue;
            }
            if !ended {
                if !countdown {
                    self.use_abilities(&bar, &left)?;
                }
                if now >= hero_at && !waiting.contains(&HERO.0) {
                    b.tap(HERO)?;
                    // not seen on the field: the first drop may have been refused. For a fallen hero the game ignores both taps
                    if !countdown && !bar.is_deployed(HERO.0) {
                        b.wait(0.3)?;
                        b.tap(self.places[0])?;
                    }
                    hero_at = b.now() + HERO_EVERY;
                }
            }
            b.wait(1.0)?;
        }
        lost("[BB] The battle did not finish in time")
    }

    /// Tap the cards of troops on the field. Some change their way of attacking with every tap, they are meant to.
    fn use_abilities(&mut self, bar: &Bar, waiting: &[i32]) -> Res<()> {
        let b = self.b;
        if self.ability_at.is_none_or(|t| b.now() < t) {
            return Ok(());
        }
        let cards: Vec<i32> = bar.deployed().into_iter().filter(|x| !waiting.contains(x)).collect();
        for x in &cards {
            b.tap((*x, CARD_Y))?;
            b.wait(0.25)?;
        }
        self.ability_at = Some(b.now() + TROOPS_EVERY);
        say!("[BB] Troop abilities used ({} cards)", cards.len());
        Ok(())
    }

    /// Every drop is checked with a new look at the bar; a refused one goes to another place next time.
    fn drop_leftovers(&mut self, cards: &[i32]) -> Res<()> {
        let b = self.b;
        say!("[BB] {} card(s) still in the bar, dropping them", cards.len());
        for &x in cards {
            let mut refused = 0;
            let mut f = b.grab()?;
            for _ in 0..12 {
                b.only_pause()?;
                let bar = Bar::read(&f);
                if surrender_button(b, &f).is_none() {
                    return Ok(());
                }
                if refused >= 4 || !bar.waiting().contains(&x) {
                    break;
                }
                let before = bar.count(b, x);
                let at = self.places.remove(0);
                b.tap((x, CARD_Y))?;
                b.wait(0.25)?;
                b.tap(at)?;
                b.wait(0.5)?;
                f = b.grab()?;
                let bar = Bar::read(&f);
                let after = bar.count(b, x);
                if !bar.waiting().contains(&x) || before.zip(after).is_some_and(|(a, b)| b < a) {
                    self.places.insert(0, at);
                } else {
                    self.places.push(at);
                    refused += 1;
                }
            }
        }
        Ok(())
    }
}
