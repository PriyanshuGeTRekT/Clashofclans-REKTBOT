mod common;
use chores::donate;
use common::*;
use core3::testing::*;
use core3::{Bot, Frame, Halt, Img};
use std::sync::{Arc, Mutex};

const REQUEST: (i32, i32) = (500, 500);
const GREEN: [u8; 3] = [60, 200, 90];

/// A clan chat with one request and the castle behind it.
struct Clan {
    /// room left in the castle
    room: usize,
    /// cards asked for, by place; the others are grey
    named: Vec<(i32, i32, usize)>,
    request: bool,
    chat: bool,
    window: bool,
    given: usize,
}

fn chat(c: &Clan) -> Img {
    if !c.chat {
        return home();
    }
    let mut s = plain([40, 45, 50]);
    let t = vision().get("chat_window").unwrap();
    paint(&mut s, &t.img, (610, 340));
    if c.request {
        fill(&mut s, (430, 475, 570, 525), GREEN);
        if !c.named.is_empty() {
            put(&mut s, "donate_requested", (150, 330));
        }
    }
    if c.window {
        fill(&mut s, (630, 180, 1470, 860), [225, 228, 230]);
        put_colour(&mut s, "tabs", "troop_dragon", (700, 640));
        for (x, y, n) in &c.named {
            if *n > 0 {
                fill(&mut s, (x - 50, y - 65, x + 50, y + 65), [200, 80, 30]);
            }
        }
        // the row of what was given
        (0..c.given as i32).for_each(|i| fill(&mut s, (660 + 14 * i, 790, 670 + 14 * i, 830), [30, 30, 30]));
    }
    s
}

fn clan(room: usize, named: &[(i32, i32, usize)], settings: &[(&str, serde_json::Value)]) -> (Arc<Mutex<Clan>>, Arc<Fake>, Bot) {
    use_repo();
    let c = Arc::new(Mutex::new(Clan { room, named: named.to_vec(), request: true, chat: false, window: false, given: 0 }));
    let inside = c.clone();
    let first = chat(&c.lock().unwrap());
    let fake = Fake::new(first, move |s, what| {
        let mut c = inside.lock().unwrap();
        if let Some(t) = tapped(what) {
            if near(t, (85, 450), 10) {
                c.chat = true;
            } else if near(t, (655, 410), 10) && !c.window {
                c.chat = false;
            } else if near(t, REQUEST, 20) && c.request {
                c.window = !c.window;
            } else if c.window && c.room > 0 {
                let asked = !c.named.is_empty();
                let hit = c.named.iter_mut().find(|n| n.2 > 0 && near(t, (n.0, n.1), 50));
                if let Some(n) = hit {
                    n.2 -= 1;
                } else if asked || !near(t, (700, 640), 30) {
                    return;
                }
                c.given += 1;
                c.room -= 1;
                if c.room == 0 {
                    (c.window, c.request) = (false, false);
                }
            }
        }
        s.screen = chat(&c);
    });
    let b = bot(fake.clone(), settings);
    (c, fake, b)
}

#[test]
fn gives_exactly_what_the_request_names() {
    let (c, _, b) = clan(20, &[(720, 260, 2), (840, 260, 1), (720, 420, 3)], &[("DONATE_ENABLED", true.into())]);
    assert!(donate::due(&b));
    donate::run(&b).unwrap();
    let c = c.lock().unwrap();
    assert_eq!((c.given, c.window, c.chat), (6, false, false));
    b.stat(|s| assert_eq!((s.troops_donated, s.requests_answered), (6, 1)));
    assert!((290.0..=300.0).contains(&(b.next_time("donate") - b.now())) || !donate::due(&b));
}

#[test]
fn gives_from_the_list_a_number_or_as_many_as_fit() {
    for (list, room, given) in [("troop_dragon:max", 7, 7), ("troop_dragon:*, troop_dragon:2", 4, 4), ("troop_dragon", 7, 3), ("troop_golem:3", 7, 0)] {
        let (c, _, b) = clan(room, &[], &[("DONATE_TROOPS", list.into())]);
        donate::run(&b).unwrap();
        assert_eq!(c.lock().unwrap().given, given, "{list} (a fixed number is given again on each of the three passes)");
        assert!(!c.lock().unwrap().chat);
        b.stat(|s| assert_eq!((s.troops_donated as usize, s.requests_answered as usize), (given, (given > 0) as usize)));
    }
}

#[test]
fn nothing_is_tapped_when_the_chat_does_not_open() {
    let mut s = home();
    fill(&mut s, (430, 475, 570, 525), GREEN); // something green in the village
    let fake = Fake::new(s, |_, _| {});
    donate::run(&bot(fake.clone(), &[])).unwrap();
    assert!(fake.taps().iter().all(|t| near(*t, (85, 450), 8)), "{:?}", fake.taps());
}

#[test]
fn donation_only_answers_and_stays_in_the_chat() {
    let (c, fake, b) = clan(5, &[], &[("DONATE_TROOPS", "troop_dragon:max".into())]);
    let start = b.now();
    donate::run_only(&b).unwrap();
    assert!((600.0..630.0).contains(&(b.now() - start)));
    assert_eq!(c.lock().unwrap().given, 5);
    assert!(c.lock().unwrap().chat);
    let touches = fake.done().iter().filter(|d| d.starts_with("swipe")).count();
    assert!((10..=14).contains(&touches), "the game stays connected: {touches}");
}

#[test]
fn donation_only_with_nothing_to_give_or_without_a_chat() {
    let (_, fake, b) = clan(5, &[], &[("DONATE_REQUESTED", false.into())]);
    assert!(!donate::due(&b));
    donate::run_only(&b).unwrap();
    assert!(fake.done().is_empty());
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    assert!(matches!(donate::run_only(&b), Err(Halt::Lost(_))));
}

#[test]
fn a_request_that_takes_nothing_is_left_alone_for_a_while() {
    let (_, fake, b) = clan(5, &[], &[("DONATE_TROOPS", "troop_golem:max".into())]);
    donate::run_only(&b).unwrap();
    let opened = tapped_in(&fake.taps(), (480, 490, 520, 510)) / 2;
    assert!((20..=30).contains(&opened), "about every 20 s in ten minutes: {opened}");
}

#[test]
fn other_light_windows_are_no_donation_window() {
    let mut s = plain([225, 228, 230]);
    assert!(!donate::window_open(&Frame::new(s.clone())));
    fill(&mut s, (0, 0, 610, 900), [30, 32, 35]);
    assert!(donate::window_open(&Frame::new(s)));
}
