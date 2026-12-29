//! The whole loop against a game made of saved screens: `CRB_ROUND=<list of "scene file">`, else these tests do nothing.
//! The pictures are private and not part of the repository. Scenes: home, menu, army, list, okay, cloud, base (several),
//! fight (one every four seconds), end, surrender.
use crate::farm::{Farm, Table};
use core3::testing::{bot, near, tapped, Fake, Scene};
use core3::{points as p, Halt, Img};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{atomic::Ordering::SeqCst, Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    Home,
    Menu,
    Army,
    List,
    Okay,
    Base,
    Fight,
    Surrender,
    End,
}

struct Game {
    pictures: HashMap<String, Vec<Img>>,
    at: At,
    base: usize,
    since: f64,
    battles: usize,
    story: Vec<String>,
    lost_taps: Vec<String>,
}

impl Game {
    fn show(&self, scene: &str, n: usize) -> Img {
        let l = &self.pictures[scene];
        l[n.min(l.len() - 1)].clone()
    }

    fn go(&mut self, s: &mut Scene, to: At) {
        self.story.push(format!("{:8.1} {:?}", s.now - 1_800_000_000.0, to));
        self.at = to;
        self.since = s.now;
    }

    fn act(&mut self, s: &mut Scene, what: &str) {
        let Some(t) = tapped(what) else { return };
        let on = |place, by| near(t, place, by);
        match self.at {
            At::Home if on(p::HOME_ATTACK_BUTTON, 90) => self.go(s, At::Menu),
            At::Menu if on(p::HOME_FIND_BATTLE_BUTTON, 60) => self.go(s, At::Army),
            At::Menu if on((190, 850), 60) => self.go(s, At::Army),
            At::Menu if t.0 > 1000 => self.go(s, At::Home),
            At::Army if on(p::HOME_ARMY_TAB_CLOSE, 40) => self.go(s, At::Home),
            At::Army if on(p::HOME_CONFIRM_ATTACK_BUTTON, 60) => self.go(s, At::Base),
            At::Army if t.1 < 120 => self.go(s, At::List),
            At::List if t.1 > 150 => self.go(s, At::Okay),
            At::Okay if t.1 > 560 => self.go(s, At::Army),
            At::Base if on(p::BATTLE_NEXT_BUTTON, 60) => {
                self.base += 1;
                self.go(s, At::Base);
            }
            At::Base if t.1 < 730 && s.now - self.since > 3.0 => self.go(s, At::Fight),
            At::Base | At::Fight if t.1 > 730 => {} // the cards
            At::Fight if t.0 < 200 && t.1 > 580 => self.go(s, At::Surrender),
            At::Fight => {}
            At::Surrender if t.0 > 800 => self.go(s, At::End),
            At::Surrender => self.go(s, At::Fight),
            At::End if on((800, 790), 90) => {
                self.battles += 1;
                self.base += 1;
                self.go(s, At::Home);
            }
            _ => self.lost_taps.push(format!("{:?} {what}", self.at)),
        }
    }

    /// The screen at this moment.
    fn screen(&mut self, s: &mut Scene) {
        let t = s.now - self.since;
        if self.at == At::Fight && t > 4.0 * self.pictures["fight"].len() as f64 {
            self.go(s, At::End);
        }
        s.screen = match self.at {
            At::Home => self.show("home", 0),
            At::Menu => self.show("menu", 0),
            At::Army => self.show("army", 0),
            At::List => self.show("list", 0),
            At::Okay => self.show("okay", 0),
            At::Base if t < 3.0 => self.show("cloud", 0),
            At::Base => self.show("base", self.base % self.pictures["base"].len()),
            At::Fight => self.show("fight", (t / 4.0) as usize),
            At::Surrender => self.show("surrender", 0),
            At::End => self.show("end", 0),
        };
    }
}

/// Play this many battles; None without the pictures.
fn play(name: &str, battles: usize, settings: &[(&str, Value)]) -> Option<(Vec<String>, Vec<String>)> {
    let list = std::fs::read_to_string(std::env::var_os("CRB_ROUND")?).expect("the list of scenes");
    let mut pictures: HashMap<String, Vec<Img>> = HashMap::new();
    for (scene, file) in list.lines().filter_map(|l| l.split_once(' ')) {
        pictures.entry(scene.into()).or_default().push(Img::load(std::path::Path::new(file)).expect(file));
    }
    let first = pictures["home"][0].clone();
    let game = Arc::new(Mutex::new(Game { pictures, at: At::Home, base: 0, since: 0.0, battles: 0, story: vec![], lost_taps: vec![] }));
    let g = game.clone();
    let fake = Fake::new(first, move |s, what| {
        let mut g = g.lock().unwrap();
        if what != "look" {
            g.act(s, what);
        }
        g.screen(s);
    });
    fake.watch();
    let b = bot(fake.clone(), settings);
    b.set_brain(Arc::new(smart::Smart::new(Box::new(crate::entry::point))));
    let ctl = b.ctl.clone();
    let (g, f) = (game.clone(), fake.clone());
    let start = std::time::Instant::now();
    let ending = std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(20));
        // one lock after the other: the game holds the first while it asks for the second
        let played = g.lock().unwrap().battles;
        let now = f.scene.lock().unwrap().now;
        if !ctl.running.load(SeqCst) || played >= battles || now > 1_800_000_000.0 + 7200.0 * battles as f64 || start.elapsed().as_secs() > 40 {
            ctl.running.store(false, SeqCst);
            return;
        }
    });
    let mut table = Table::default();
    let mut again = 0;
    let r = loop {
        match Farm::new(&b, &mut table).play() {
            Ok(end) if again < 50 => {
                println!("-- {end:?}");
                again += 1;
            }
            // what the program does: find the way home and go on
            Err(Halt::Lost(why) | Halt::Failed(why)) if again < 50 => {
                println!("-- lost: {why}");
                again += 1;
            }
            Err(Halt::Restarted | Halt::Recovery) if again < 50 => again += 1,
            r => break r,
        }
    };
    b.ctl.running.store(false, SeqCst);
    ending.join().unwrap();
    let g = game.lock().unwrap();
    println!("== {name}: {r:?}, {} battles\n{}\nunused taps: {:#?}", g.battles, g.story.join("\n"), g.lost_taps);
    assert_eq!(r, Err(Halt::Stopped), "{name}");
    assert!(g.battles >= battles, "{name}: only {} battles", g.battles);
    Some((g.story.clone(), fake.done()))
}

#[test]
fn electro_dragons() {
    play("edragon", 2, &[("HOME_ATTACK_ONLY", json!(true)), ("SELECTED_ATTACK_STRATEGY", json!("edragon"))]);
}

/// Every job is on, and the village answers to nothing but the attack button: each job has to give up by itself.
#[test]
fn every_job_against_a_village_that_does_not_answer() {
    let modes = ["HOME_ATTACK_ONLY", "BB_ONLY", "DONATE_ONLY", "CG_ONLY", "MULTI_VILLAGE_ENABLED", "BB_ROTATE", "SMART_ECON_IDLE_WHEN_FULL", "SCHED_ACTIVE_HOURS_ENABLED",
        "END_CONDITIONS_ENABLED", "LOOTMAX_ENABLED", "SMART_CANARY", "SMART_SPEND_AWARE", "SMART_ECON_NEXT"];
    let catalogue = core3::config::catalogue();
    let on: Vec<(String, Value)> = catalogue["settings"].as_array().unwrap().iter().filter(|s| s["kind"] == "bool")
        .filter_map(|s| s["key"].as_str()).filter(|k| !modes.contains(k)).map(|k| (k.to_string(), json!(true)))
        .chain(modes.map(|k| (k.to_string(), json!(false)))).collect();
    let on: Vec<(&str, Value)> = on.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    play("everything", 2, &on);
}

#[test]
fn half_loot() {
    play("lootmax", 2, &[("HOME_ATTACK_ONLY", json!(true)), ("LOOTMAX_ENABLED", json!(true))]);
}

#[test]
fn skips_poor_bases() {
    let r = play("minimum", 1, &[("HOME_ATTACK_ONLY", json!(true)), ("ATTACK_MIN_GOLD", json!(1_300_000))]);
    if let Some((story, _)) = r {
        assert!(story.iter().filter(|s| s.ends_with("Base")).count() >= 2, "a base was skipped");
    }
}
