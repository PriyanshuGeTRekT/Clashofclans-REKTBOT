//! Damage, stars, speed button and ranked counter off saved screens, one line of JSON per picture: `ends <list of files>`.
use attack::{finish, ranked, speed};
use core3::{Frame, Vision};
use rayon::prelude::*;
use serde_json::json;

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).expect("list of files")).expect("list of files");
    let v = Vision::new();
    let one = v.get("fastforward").expect("picture");
    let out: Vec<String> = list.lines().collect::<Vec<_>>().par_iter().filter_map(|p| {
        let f = Frame::new(core3::Img::load(std::path::Path::new(p))?);
        if (f.w, f.h) != (1600, 900) {
            return None;
        }
        let at = speed::find_one(&f, &one.img);
        let box_ = at.unwrap_or((1478, 466, 1575, 569));
        Some(json!({"file": p, "damage": finish::damage(&v, &f), "stars": finish::stars(&v, &f), "one": at, "four": speed::shows_four(&f, box_),
            "counter": ranked::counter(&v, &f), "end": v.is_battle_end(&f), "end_stars": v.battle_stars(&f)}).to_string())
    }).collect();
    println!("{}", out.join("\n"));
}
