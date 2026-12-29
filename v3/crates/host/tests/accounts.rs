//! A made-up account list: cards with bars for letters, three on a page.
use core3::device::Device;
use core3::testing::*;
use core3::{paths, points as p, Bot, Halt, Img, Res};
use host::accounts;
use std::sync::{Arc, Mutex, MutexGuard};

const LEFT: i32 = 1000;

fn bar(s: &mut Img, x: i32, y: i32, w: i32, h: i32, grey: u8) {
    paint(s, &Img::filled(w as usize, h as usize, grey), (x, y));
}

/// An account: its name in bars that no other account has, then two more lines. Without a number: the login card.
fn card(s: &mut Img, y: i32, account: Option<usize>) {
    bar(s, LEFT, y, 480, 150, 235);
    let edge = vision().get("profile_box").unwrap();
    paint(s, &edge.img, (LEFT, y));
    let Some(n) = account else { return bar(s, LEFT + 180, y + 60, 200, 20, 40) };
    let mut x = LEFT + 170;
    for i in 0..9 {
        let w = 4 + (n * 7 + i * i * (n + 3)) as i32 % 11;
        bar(s, x, y + 11 + 12, w, 18, 30);
        x += w + 5;
    }
    bar(s, LEFT + 185, y + 11 + 55, 150, 14, 90);
    bar(s, LEFT + 185, y + 11 + 90, 120, 14, 150);
}

/// The list from this account on, with the login card at its end.
fn list(first: usize, count: usize) -> Img {
    let mut s = plain([245, 245, 245]);
    put(&mut s, "profile_screen", (300, 60));
    for row in 0..3 {
        if first + row <= count {
            card(&mut s, 140 + row as i32 * 220, Some(first + row).filter(|n| *n < count));
        }
    }
    s
}

/// The village, its settings, the list, and the village of the account that was tapped.
fn game(count: usize, loads: bool) -> Arc<Fake> {
    let mut first = 0usize;
    Fake::new(home(), move |s, what| {
        if let Some(at) = tapped(what) {
            if near(at, p::HOME_OPEN_PROFILES, 8) && s.step == 0 {
                (s.step, first) = (1, 0);
                s.screen = list(0, count);
            } else if s.step == 1 && near(at, p::HOME_CLOSE_PROFILES, 8) {
                s.step = 0;
                s.screen = home();
            } else if s.step == 1 && at.0 > LEFT {
                s.step = 100 + first + ((at.1 - 140) / 220) as usize;
                s.screen = if loads { home() } else { plain([0, 0, 0]) };
            }
        } else if what.starts_with("swipe") && s.step == 1 {
            let y: Vec<i32> = what.split(' ').skip(1).map(|v| v.parse().unwrap()).collect();
            let rows = (y[1] - y[3]) / 190; // a page is three rows, half a page is one
            first = (first as i32 + rows).clamp(0, (count as i32 - 2).max(0)) as usize;
            s.screen = list(first, count);
        }
    })
}

/// All of these use the same folder.
fn fresh() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    use_repo();
    let _ = std::fs::remove_dir_all(paths::data("profiles"));
    std::fs::create_dir_all(paths::data("profiles")).unwrap();
    one
}

fn nobody(_: &str, _: &[String]) -> Res<bool> {
    Ok(false)
}

#[test]
fn finds_every_account_once_and_not_the_login_card() {
    let _one = fresh();
    let fake = game(7, true);
    let b = bot(fake.clone(), &[]);
    assert_eq!(accounts::calibrate(&b, 7, &mut nobody), Ok(7));
    assert_eq!((accounts::calibrated(), accounts::enabled().len()), (7, 7));
    assert_eq!(fake.scene.lock().unwrap().step, 0, "the list is closed again");
    for name in accounts::enabled() {
        assert!(paths::data("profiles").join(&name).join("config.json").is_file(), "{name} has settings");
    }
    // a second time finds nothing new, and asks when more are wanted
    let names = accounts::enabled();
    let mut asked = 0;
    let more = accounts::calibrate(&b, 9, &mut |_, _| { asked += 1; Ok(asked < 2) });
    assert_eq!((more, asked, accounts::enabled()), (Ok(7), 2, names));
}

#[test]
fn changes_to_the_right_account() {
    let _one = fresh();
    let fake = game(7, true);
    let b = bot(fake.clone(), &[]);
    accounts::calibrate(&b, 7, &mut nobody).unwrap();
    let names = accounts::enabled();
    for (n, name) in names.iter().enumerate() {
        fake.scene.lock().unwrap().step = 0;
        assert_eq!(accounts::switch(&b, name, &mut || ()), Ok(true), "{name}");
        assert_eq!(fake.scene.lock().unwrap().step, 100 + n, "{name}");
    }
}

#[test]
fn an_account_that_is_not_there_is_never_guessed() {
    let _one = fresh();
    let b = bot(game(7, true), &[]);
    accounts::calibrate(&b, 7, &mut nobody).unwrap();
    let last = accounts::enabled().pop().unwrap();
    let fake = game(6, true);
    let b = bot(fake.clone(), &[]);
    assert_eq!(accounts::switch(&b, &last, &mut || ()), Ok(false));
    assert!(fake.scene.lock().unwrap().step < 100, "no card was tapped");
    assert_eq!(accounts::switch(&b, "nobody", &mut || ()), Ok(false));
    // a village that does not load
    let fake = game(7, false);
    let b = bot(fake.clone(), &[]);
    assert_eq!(accounts::switch(&b, &accounts::enabled()[0], &mut || ()), Ok(false));
}

#[test]
fn stop_ends_it() {
    let _one = fresh();
    let b = bot(game(3, true), &[]);
    b.ctl.stop();
    assert_eq!(accounts::calibrate(&b, 3, &mut nobody), Err(Halt::Stopped));
}

/// An emulator whose screenshots miss the account list.
struct Blind(Arc<Fake>, Mutex<usize>);

impl Device for Blind {
    fn screenshot(&self) -> Res<Img> {
        let shot = self.0.screenshot()?;
        Ok(if self.0.scene.lock().unwrap().step == 1 { plain([90, 120, 100]) } else { shot })
    }
    fn input(&self, c: &str) -> Res<()> { self.0.input(c) }
    fn shell(&self, c: &str) -> String { self.0.shell(c) }
    fn pinch(&self, a: [(i32, i32); 2], b: [(i32, i32); 2], n: i32) -> bool { self.0.pinch(a, b, n) }
    fn drag(&self, a: (i32, i32), b: (i32, i32), s: f64) -> bool { self.0.drag(a, b, s) }
    fn recorded(&self) -> Option<Img> {
        *self.1.lock().unwrap() += 1;
        self.0.screenshot().ok()
    }
    fn now(&self) -> f64 { self.0.now() }
    fn wait(&self, s: f64) { self.0.wait(s) }
}

#[test]
fn reads_the_list_from_a_recording_where_screenshots_miss_it() {
    let _one = fresh();
    let model = bot(game(5, true), &[]);
    let dev = Arc::new(Blind(game(5, true), Mutex::new(0)));
    let b = Bot::new(dev.clone(), model.ctl.clone(), vision(), (*model.cfg()).clone());
    assert_eq!(accounts::calibrate(&b, 5, &mut nobody), Ok(5));
    assert!(*dev.1.lock().unwrap() >= 2);
    assert_eq!(accounts::switch(&b, &accounts::enabled()[4], &mut || ()), Ok(true));
}

fn config_only() -> bool {
    std::fs::read_dir(paths::data("profiles")).unwrap().flatten().all(|e| e.path().is_file()) && paths::data("profiles/config.json").is_file()
}

#[test]
fn a_new_name_goes_everywhere() {
    let _one = fresh();
    let b = bot(game(3, true), &[]);
    accounts::calibrate(&b, 3, &mut nobody).unwrap();
    let mut list = accounts::all();
    (list[0].1, list[2].1) = (false, false);
    accounts::save_list(&list).unwrap();
    core3::config::change("START_PROFILE", list[0].0.clone().into(), None).unwrap();
    assert_eq!(accounts::rename(&list[0].0, "  Big Chief! "), Ok("big_chief".into()));
    assert_eq!(accounts::all()[0], ("big_chief".into(), false));
    assert_eq!(accounts::enabled(), [list[1].0.clone()]);
    assert_eq!(core3::config::load(None).text("START_PROFILE"), "big_chief");
    assert!(accounts::rename("big_chief", &list[1].0).is_err() && accounts::rename("big_chief", "!!").is_err() && accounts::rename("nobody", "x").is_err());
    assert!(std::fs::read_to_string(paths::data("profiles/order.txt")).unwrap().starts_with("big_chief\n"));
    accounts::forget_all().unwrap();
    assert!(accounts::calibrated() == 0 && config_only(), "only the main settings are left");
}
