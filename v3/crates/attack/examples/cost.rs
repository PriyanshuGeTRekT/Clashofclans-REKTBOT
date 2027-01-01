//! What one look costs, on saved screens: `cargo run --release -p attack --example cost -- <pictures>`
use attack::{bar::{Bar, Look}, finish, speed};
use core3::{freeze::Freeze, Frame, Img, Vision};
use std::time::Instant;

#[cfg(target_os = "macos")]
#[global_allocator]
static MEMORY: core3::memory::Pieces = core3::memory::Pieces;

fn main() {
    let v = Vision::new();
    let clock = |name: &str, f: &mut dyn FnMut()| {
        f();
        let (cpu, t) = (cpu(), Instant::now());
        (0..20).for_each(|_| f());
        println!("  {name:<22} {:>7.2} ms   cpu {:>7.2} ms", t.elapsed().as_secs_f64() * 50.0, (self::cpu() - cpu) * 50.0);
    };
    for p in std::env::args().skip(1) {
        let img = Img::load(std::path::Path::new(&p)).expect("a picture");
        println!("{p}");
        let new = || Frame::new(img.clone());
        clock("copy", &mut || { new(); });
        clock("grey", &mut || { new().grey(); });
        clock("battle end", &mut || { v.end_button(&new()); });
        clock("battle", &mut || { v.is_battle(&new()); });
        clock("home", &mut || { v.is_home(&new()); });
        clock("error windows", &mut || { v.error_window(&new(), 0.8, core3::points::ERROR_POPUP_CHECK_REGION); });
        clock("town hall", &mut || { v.townhall(&new()); });
        clock("loot", &mut || { v.enemy_loot(&new()); });
        clock("damage", &mut || { finish::damage(&v, &new()); });
        clock("bar", &mut || { Bar::read(&v, &new(), &mut Some(false)); });
        clock("heroes", &mut || { Look::new(&new()).heroes_out(); });
        clock("reward window", &mut || { v.any(&new(), &["pick_battle_reward", "pick_end_battle_reward"], core3::points::PICK_BATTLE_REWARD_THRESHOLD, core3::points::PICK_BATTLE_REWARD_REGION); });
        clock("frozen", &mut || { Freeze::default().frozen(new().grey(), 0.0); });
        clock("speed button", &mut || { speed::find_one(&img, &v.get("fastforward").unwrap().img); });
        println!("  memory {} MB", memory());
    }
}

#[cfg(unix)]
fn memory() -> usize {
    let id = std::process::id().to_string();
    if cfg!(target_os = "macos") {
        // what the Activity Monitor shows; the other number also counts pages the system may take at any time
        let out = std::process::Command::new("footprint").args(["-f", "bytes", &id]).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let n = text.split("Footprint: ").nth(1).and_then(|s| s.split(' ').next()).and_then(|s| s.parse::<usize>().ok());
        return n.unwrap_or(0) / 1_000_000;
    }
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &id]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<usize>().unwrap_or(0) / 1024
}

#[cfg(not(unix))]
fn memory() -> usize {
    0
}

#[cfg(unix)]
fn cpu() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "cputime=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().split(':').fold(0.0, |s, p| s * 60.0 + p.parse::<f64>().unwrap_or(0.0))
}

#[cfg(not(unix))]
fn cpu() -> f64 {
    0.0
}
