//! Where the airship and the workshop are on a running game, drag by drag. Nothing is tapped, except with `fly`: to the
//! Clan Capital and back.
//!     CRB_APP_DIR=<folder> shore_look <folder for the pictures> [host port [usual|fly]]
use clan::shore;
use core3::{config, device::Adb, zoom, Bot, Control, Vision};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(&args[1]);
    let at = |i: usize, other: &str| args.get(i).cloned().unwrap_or(other.into());
    let ctl = Arc::new(Control::default());
    ctl.start();
    let adb = Adb::new(ctl.clone(), &at(2, "127.0.0.1"), &at(3, "5555"));
    let b = Bot::new(Arc::new(adb), ctl, Arc::new(Vision::new()), config::load(None));
    let usual = at(4, "") == "usual";
    if at(4, "") == "fly" {
        let there = shore::on_capital(&b, &b.grab().expect("picture")) || shore::next_raid(&b, &b.grab().expect("picture")).is_some();
        println!("there: {:?}", there || shore::fly(&b).unwrap_or(false));
        let _ = std::fs::write(out.join("there.jpg"), b.grab().map(|f| f.img.jpeg(80)).unwrap_or_default());
        return println!("home again: {:?}", shore::go_home(&b).ok());
    }
    println!("zoomed out: {:?}", if usual { zoom::out_home(&b) } else { zoom::out(&b) }.is_ok());
    let _ = b.wait(0.8);
    for n in 0..=shore::DRAGS.len() {
        if n > 0 {
            let _ = shore::drag(&b, shore::DRAGS[n - 1]);
        }
        let Ok(f) = b.grab() else { return println!("no picture") };
        let _ = std::fs::write(out.join(format!("look{n}.jpg")), f.img.jpeg(80));
        println!("{n}: airship {:?}, workshop {:?}", shore::best(&b, &f, &shore::AIRSHIP), shore::best(&b, &f, &shore::WORKSHOP));
    }
    let _ = shore::drag_back(&b, &shore::DRAGS);
}
