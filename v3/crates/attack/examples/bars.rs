//! What is read off saved battle screens, one line of JSON per picture: `bars <list of files>`.
use attack::{bar, bar::Bar, redline};
use core3::{Frame, Vision};
use rayon::prelude::*;
use serde_json::json;

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).expect("list of files")).expect("list of files");
    let v = Vision::new();
    let start = std::time::Instant::now();
    let out: Vec<String> = list.lines().collect::<Vec<_>>().par_iter().filter_map(|p| {
        let f = Frame::new(core3::Img::load(std::path::Path::new(p))?);
        let look = bar::Look::new(&f);
        let bar = Bar::read(&v, &f, &mut None);
        let heroes: Vec<_> = bar.of(bar::Kind::Hero).map(|c| json!([c.name, format!("{:?}", look.hero(c.x)), look.hero_waits(c.at())])).collect();
        let r = |v: &f64| (v * 10.0).round() / 10.0;
        Some(json!({
            "file": p, "battle": v.is_battle(&f), "end": v.is_battle_end(&f), "home": v.is_home(&f), "small": bar.small,
            "cards": bar.cards.iter().map(|c| json!([format!("{:?}", c.kind), c.name, c.x, c.y, c.count])).collect::<Vec<_>>(),
            "slots": look.slots().iter().map(|s| json!([format!("{:?}", s.kind), s.x, s.y, s.small])).collect::<Vec<_>>(),
            "heroes": heroes, "ready": look.ready_heroes(), "siege_out": bar.siege().map(|s| look.siege_is_out(s.x)),
            "red": redline::detect(&f).map(|l| l.0.iter().map(|d| d.iter().map(r).collect::<Vec<_>>()).collect::<Vec<_>>()),
        }).to_string())
    }).collect();
    println!("{}", out.join("\n"));
    eprintln!("{} pictures in {:.1} s", out.len(), start.elapsed().as_secs_f64());
}
