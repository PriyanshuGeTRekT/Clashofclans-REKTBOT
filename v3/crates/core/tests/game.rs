use core3::testing::*;
use core3::{actions, recovery, zoom, Frame, Halt};

#[test]
fn knows_the_village_and_a_darkened_one() {
    let v = vision();
    let f = Frame::new(home());
    assert!(v.is_home(&f) && !v.is_battle(&f) && !v.is_battle_end(&f));
    assert!(!v.is_home(&Frame::new(f.map(|p| p / 2))), "a window darkens the village: not home");
}

#[test]
fn stop_ends_a_wait_at_once() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    b.ctl.stop();
    assert_eq!(b.wait(1000.0), Err(Halt::Stopped));
    assert_eq!(b.grab().err(), Some(Halt::Stopped));
    assert_eq!(b.tap((5, 5)), Err(Halt::Stopped));
}

#[test]
fn a_break_keeps_the_bot_still_but_not_in_a_battle() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let start = b.now();
    b.ctl.set_hold(start + 900.0);
    b.only_pause().unwrap();
    assert!(b.now() - start < 1.0, "a battle goes on");
    b.pause_point().unwrap();
    assert!((900.0..905.0).contains(&(b.now() - start)), "{}", b.now() - start);
    b.ctl.set_hold(b.now() + 900.0);
    b.ctl.stop();
    assert_eq!(b.pause_point(), Err(Halt::Stopped));
}

#[test]
fn the_village_is_left_to_the_other_device() {
    let mut s = plain([40, 40, 40]);
    put(&mut s, "error_device", (800, 420));
    let fake = Fake::new(s, |s, what| if tapped(what).is_some() { s.screen = home() });
    let b = bot(fake.clone(), &[("DEVICE_CONFLICT_WAIT_MINUTES", 3.into())]);
    let start = b.now();
    assert_eq!(b.grab().err(), Some(Halt::Restarted));
    assert!(b.now() - start >= 180.0, "it waits before it takes the village back");
    assert!(near(fake.taps()[0], (558, 511), 8), "Reload, inside the window: {:?}", fake.taps());
}

#[test]
fn recovery_restarts_the_game_only_when_lost() {
    let fake = Fake::new(home(), |_, _| {});
    let b = bot(fake.clone(), &[]);
    recovery::run(&b, true).unwrap();
    assert!(fake.done().is_empty(), "the village is there: nothing to do");
    fake.scene.lock().unwrap().screen = plain([10, 10, 10]);
    recovery::run(&b, false).unwrap();
    assert!(fake.done().iter().any(|d| d.contains("force-stop")) && fake.done().iter().any(|d| d.contains("monkey")));
}

#[test]
fn a_red_cross_is_tapped_and_a_green_okay_is_not() {
    let mut s = plain([90, 90, 90]);
    put(&mut s, "okay_button", (800, 600));
    let fake = Fake::new(s, |_, _| {});
    let b = bot(fake.clone(), &[]);
    assert_eq!(actions::close_popups(&b, 3).unwrap(), None);
    assert!(fake.taps().is_empty());
    put(&mut fake.scene.lock().unwrap().screen, "upgrade_window_close", (1300, 120));
    assert_eq!(actions::close_popups(&b, 1).unwrap(), Some(actions::Closed::Cross));
    assert!(near(fake.taps()[0], (1300, 120), 8));
}

#[test]
fn every_account_has_its_own_timers() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    b.set_account(Some("one"));
    b.later("collect", 600.0);
    assert!(!b.due("collect"));
    b.set_account(Some("two"));
    assert!(b.due("collect"));
}

#[test]
fn zooming_out_uses_two_fingers() {
    let fake = Fake::new(home(), |_, _| {});
    let b = bot(fake.clone(), &[]);
    assert!(zoom::out(&b).unwrap());
    assert_eq!(fake.done(), ["pinch"]);
}

/// "Items Delivered": a white window of the store, which has no red X and no green button.
#[test]
fn the_store_window_is_closed_by_its_cross() {
    let window = |button: bool| {
        let mut s = home();
        paint(&mut s, &core3::Img { w: 924, h: 596, c: 3, d: vec![255; 924 * 596 * 3] }, (338, 152));
        if button {
            let okay = core3::Img::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/store_okay.png")).unwrap();
            paint(&mut s, &okay, (700, 615));
        }
        s
    };
    let fake = Fake::new(window(true), |s, what| {
        if tapped(what).is_some() {
            s.screen = home();
        }
    });
    let b = bot(fake.clone(), &[]);
    assert_eq!(actions::close_popups(&b, 2).unwrap(), Some(actions::Closed::Cross));
    assert!(fake.taps().len() == 1 && near(fake.taps()[0], (1217, 199), 12), "{:?}", fake.taps());
    for s in [home(), plain([255; 3]), window(false)] {
        assert_eq!(b.vision.store_window(&Frame::new(s)), None);
    }
}
