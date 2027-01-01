//! What the open window costs while the bot runs: `cargo run --release -p window --example load -- <seconds>`
//! A real window with a made-up program behind it: a picture of the game every 1.5 s, the clock, and now and then news.
#[allow(dead_code)]
#[path = "../tests/common/mod.rs"]
mod common;
use common::{hello, Fake, Look};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use window::slint::{self, ComponentHandle, LogicalSize, Timer, TimerMode};
use window::View;

fn main() {
    let seconds: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select().unwrap();
    let p = Rc::new(Fake { asked: Default::default(), log: Default::default(), values: Default::default() });
    let v = View::new(p, hello(&Look { phase: "running", ..Default::default() })).unwrap();
    v.ui.window().set_size(LogicalSize::new(1180.0, 800.0));
    v.ui.show().unwrap();
    v.begin();
    let (frames, n) = (Timer::default(), Rc::new(Cell::new(0)));
    let (w, count) = (v.clone(), n.clone());
    frames.start(TimerMode::Repeated, Duration::from_millis(1500), move || {
        count.set(count.get() + 1);
        w.event(&format!("[\"frame\", {}]", count.get()));
    });
    Timer::single_shot(Duration::from_secs(seconds), || slint::quit_event_loop().unwrap());
    slint::run_event_loop_until_quit().unwrap();
    println!("{} pictures in {seconds} s", n.get());
}
