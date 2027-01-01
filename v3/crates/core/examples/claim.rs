//! Claims the reward of a battle that is over, on a real emulator, and touches nothing else. For a look at new screens:
//! `cargo run --release -p core3 --example claim -- 127.0.0.1:5555 <minutes> [folder for pictures]`
use core3::{actions, device::Adb, log, Bot, Config, Control, EndButton, Vision};
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (host, port) = a[1].split_once(':').expect("address:port");
    let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(a[2].parse::<f64>().expect("minutes") * 60.0);
    let ctl = Arc::new(Control::default());
    ctl.start();
    let b = Bot::new(Arc::new(Adb::new(ctl.clone(), host, port)), ctl, Arc::new(Vision::new()), Config::default());
    let mut done = 0;
    while std::time::Instant::now() < end {
        let f = match b.grab_plain() {
            Ok(f) => f,
            Err(e) => {
                println!("no picture: {e:?}");
                break;
            }
        };
        let start = std::time::Instant::now();
        let button = b.vision.end_button(&f);
        if let Some((EndButton::Card, at)) = button {
            println!("{} claim button at {at:?}, found in {:?}", chrono::Local::now().format("%H:%M:%S"), start.elapsed());
            let _ = b.wait(2.0); // the loot is counted up
            if b.grab_plain().is_ok_and(|f| b.vision.end_button(&f).is_some()) {
                let _ = b.tap(at);
                let _ = b.wait(1.5);
                println!("{} -> {:?}", chrono::Local::now().format("%H:%M:%S"), actions::open_card(&b));
                if let (Some(dir), Ok(f)) = (a.get(3), b.grab_plain()) {
                    done += 1;
                    let _ = f.save(std::path::Path::new(&format!("{dir}/after-claim-{done}.png")));
                }
            }
        }
        let _ = b.wait(3.0);
    }
    let _ = log::since(0);
}
