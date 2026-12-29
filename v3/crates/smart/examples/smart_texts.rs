//! The reports from a data folder and what goals become: `smart_texts <file with goals>` (the folder is CRB_INSTANCE_DIR).
use core3::Config;
use smart::{economy, goals, ledger};

fn main() {
    let mut other = Config::default();
    other.set("SMART_ECON_MAX_SKIPS", 3);
    other.set("SMART_ECON_DARK_WEIGHT", 200);
    let c = Config::default();
    println!("{}\n{}\n{}\n{}\n----", economy::report(&c, [false; 3]), economy::report(&c, [true, false, false]), economy::report(&other, [false; 3]), ledger::summary());
    let file = std::env::args().nth(1).expect("file with goals");
    for t in std::fs::read_to_string(file).expect("goals").lines().filter(|l| !l.is_empty()) {
        let p = goals::read(t, &c);
        let list: Vec<String> = p.changes.iter().map(|c| format!("{}={}", c.key, c.value)).collect();
        println!("{t} => {} | {}", list.join(", "), p.summary.split("Try").next().unwrap_or("").matches('"').count() / 2);
    }
}
