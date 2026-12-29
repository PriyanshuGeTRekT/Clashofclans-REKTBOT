//! What this part of the bot reads off saved screens, one line of JSON per picture: `clan_readings <list of files>`.
//! Text is only read (with Tesseract) on the raid map.
use clan::{capital, forge, raid, shore, tiles};
use core3::testing::{bot, plain, Fake};
use core3::{points as p, Frame, Img};
use serde_json::{json, Value};

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).expect("a list of files")).expect("list of files");
    let b = bot(Fake::new(plain([0, 0, 0]), |_, _| {}), &[]);
    let v = b.vision.clone();
    let round = |x: f32| (x as f64 * 1000.0).round() / 1000.0;
    let units: Vec<String> = v.group("army_edit").keys().cloned().collect();
    let start = std::time::Instant::now();
    let mut spent = [0f64; 5];
    let mut n = 0;
    for file in list.lines() {
        let Some(img) = Img::load(std::path::Path::new(file)).filter(|i| (i.w, i.h) == (1600, 900)) else { continue };
        n += 1;
        let f = Frame::new(img);
        let find = |key: &str, area| v.find(&f, key, 0.8, area);
        let ship = |t: std::time::Instant, keys: &[&str], spent: &mut f64| {
            let s = shore::best(&b, &f, keys);
            *spent += t.elapsed().as_secs_f64();
            json!([s.filter(|s| s.0 >= 0.7).map(|s| s.1), round(s.map_or(0.0, |s| s.0))])
        };
        f.grey();
        let (a, w) = (ship(std::time::Instant::now(), &shore::AIRSHIP, &mut spent[0]), ship(std::time::Instant::now(), &shore::WORKSHOP, &mut spent[0]));
        let t = std::time::Instant::now();
        let page: Vec<Value> = tiles::read(&v, &f).iter().map(|t| {
            let kind = match t.kind {
                tiles::Kind::Home => "home",
                tiles::Kind::BuilderBase => "bb",
                tiles::Kind::Running => "active",
                tiles::Kind::Failed => "failed",
            };
            json!([kind, t.name, round(t.score), t.points, t.at])
        }).collect();
        if !page.is_empty() {
            spent[1] += t.elapsed().as_secs_f64();
        }
        let t = std::time::Instant::now();
        let targets: Vec<Value> = raid::buildings(&f).iter().map(|(at, s)| json!([at.0, at.1, round(*s)])).collect();
        spent[2] += t.elapsed().as_secs_f64();
        let word = |area, key: &str, most| forge::words(&b, &f, area, key, most);
        let t = std::time::Instant::now();
        let row: Vec<Value> = units.iter().filter_map(|u| {
            let area = if u.contains("spell") { (690, 345, 1570, 485) } else { (690, 230, 1570, 370) };
            clan::row_card(&v, &f, u, area).map(|at| json!([at, u]))
        }).collect();
        spent[3] += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let active = tiles::running_name(&v, &f).map(|(n, s)| json!([n, round(s)]));
        spent[4] += t.elapsed().as_secs_f64();
        println!("{}", json!({"file": file, "tiles": page, "busy": tiles::running(&f), "failed": tiles::failed(&f), "points": tiles::own_points(&v, &f),
            "finished": tiles::all_done(&v, &f),
            "ui": (["ui_cooldown", "ui_start", "ui_trash", "ui_okay"].map(|k| find(k, p::CLAN_GAMES_REGION))),
            "events": [v.find(&f, "ui_events_button", 0.75, (200, 770, 860, 900)), find("events_title", (650, 30, 950, 105)), find("cg_event_title", (240, 110, 1360, 860))],
            "title": [shore::on_capital(&b, &f), shore::on_raid_map(&b, &f)], "districts": shore::on_raid_map(&b, &f).then(|| raid::districts(&f)),
            "read": shore::on_raid_map(&b, &f).then(|| [raid::attack_button(&b, &f, false, true), raid::attack_button(&b, &f, true, true)]), "fight": raid::in_battle(&f), "cards": raid::live_cards(&f),
            "attack": [raid::attack_button(&b, &f, false, false), raid::attack_button(&b, &f, true, false)], "targets": targets,
            "capital": [find("capital_next_raid", (600, 740, 1000, 860)), find("capital_attack_now", (500, 80, 1100, 180)), find("capital_end_map", (300, 330, 1300, 900)),
                find("capital_treasury_line", (590, 110, 1010, 600)), find("capital_treasury_button", (560, 690, 1300, 860)),
                find("capital_treasury_title", (560, 15, 1040, 95)), capital::contribute_button(&b, &f)],
            "words": [word((640, 90, 960, 160), "forge_title", 1), word((131, 480, 1474, 584), "forge_collect", 8), word((131, 480, 1474, 584), "forge_craft", 6),
                word((600, 190, 990, 245), "forge_start_title", 1), word((700, 600, 912, 692), "forge_craft", 1)],
            "red": [forge::is_red(&f, (515, 482, 676, 516)), forge::is_red(&f, (516, 528, 558, 560))],
            "hue": ([(437, 303), (592, 303), (747, 303)].map(|at| forge::hue(&f, at))),
            "active": active, "ship": a, "works": w, "row": row}));
    }
    let each = |i: usize| spent[i] * 1000.0 / n.max(1) as f64;
    eprintln!("{n} pictures in {:.1} s; per picture: airship and workshop {:.0} ms, tiles {:.0} ms, buildings {:.0} ms, army row {:.0} ms, running challenge {:.0} ms",
              start.elapsed().as_secs_f64(), each(0), each(1), each(2), each(3), each(4));
}
