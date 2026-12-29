//! What the bot reads off saved screens, one line of JSON per picture: `readings <list of files> <all|quick>`.
use core3::{Frame, Vision};
use rayon::prelude::*;
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = Vision::new();
    let list = std::fs::read_to_string(&a[1]).expect("list of files");
    let all = a.get(2).is_some_and(|m| m == "all");
    let start = std::time::Instant::now();
    let out: Vec<String> = list.lines().collect::<Vec<_>>().par_iter().filter_map(|p| {
        let f = Frame::new(core3::Img::load(std::path::Path::new(p))?);
        let fill: Vec<f64> = v.storage_fill(&f).iter().map(|x| (x * 1000.0).round() / 1000.0).collect();
        let loot = v.read_loot(&f);
        let mut j = json!({"file": p, "home": v.is_home(&f), "battle": v.is_battle(&f), "end": v.is_battle_end(&f), "next": v.has_next(&f),
            "loot": [loot.0, loot.1], "enemy": v.enemy_loot(&f), "fill": fill, "builders": v.builders_free(&f), "bb": v.is_builder_base(&f),
            "stars": v.battle_stars(&f), "won": v.battle_loot(&f), "okay": v.find_okay(&f), "walls": v.wall_level(&f), "line": v.wall_line(&f),
            "army": v.army_bars(&f), "request": v.request_button(&f, true), "error": v.error_window(&f, 0.85, f.whole()).map(|e| (e.0, e.1))});
        if all {
            j["th"] = json!(v.townhall(&f).map(|t| (t.0, t.1)));
        }
        Some(j.to_string())
    }).collect();
    println!("{}", out.join("\n"));
    eprintln!("{} pictures in {:.1} s", out.len(), start.elapsed().as_secs_f64());
}
