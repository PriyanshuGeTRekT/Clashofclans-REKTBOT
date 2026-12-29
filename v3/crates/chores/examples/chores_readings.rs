//! What the chores read off saved screens, one line of JSON per picture: `chores_readings <list of files>`.
use chores::{collect, donate, helpers, obstacles, trader, treasury};
use core3::{testing, Frame, Img};
use rayon::prelude::*;
use serde_json::{json, Map, Value};
use std::time::Instant;

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).expect("list of files")).expect("list of files");
    let b = testing::bot(testing::Fake::new(testing::plain([0, 0, 0]), |_, _| {}), &[]);
    list.lines().collect::<Vec<_>>().par_iter().for_each(|&p| {
        let Some(img) = Img::load(std::path::Path::new(p)).filter(|i| (i.w, i.h) == (1600, 900)) else { return };
        let f = Frame::new(img);
        let (mut out, mut times) = (Map::new(), Map::new());
        let mut put = |key: &str, look: &dyn Fn() -> Value| {
            let start = Instant::now();
            out.insert(key.into(), look());
            times.insert(key.into(), json!(start.elapsed().as_millis() as f64 / 1000.0));
        };
        let village = collect::village(&f);
        for (key, limit) in [("collect_bubble_gold", 0.78), ("collect_bubble_elixir", 0.78), ("collect_bubble_dark", 0.78), ("collect_bubble_gem", 0.78),
            ("collect_bubble_bb_gold", 0.78), ("collect_bubble_bb_elixir", 0.78), ("collect_bubble_bb_axes", 0.78), ("collect_label", 0.75)] {
            put(key, &|| json!(collect::spots(&b, &village, key, limit)));
        }
        put("castle", &|| json!(treasury::labels(&b, &f)));
        put("cart", &|| json!(collect::cart_by_looks(&b, &f)));
        put("cart_open", &|| json!(collect::cart_open(&b, &f)));
        put("cart_green", &|| json!(collect::cart_full(&f)));
        put("treasury", &|| json!(treasury::is_open(&b, &f)));
        put("fill", &|| json!(treasury::fill(&f)));
        put("take", &|| json!(treasury::collect_button(&f)));
        put("tent", &|| json!(trader::find_tent(&b, &f)));
        put("shop", &|| json!(trader::is_open(&b, &f)));
        put("tab", &|| json!(trader::raid_tab(&b, &f)));
        put("medals", &|| json!(trader::medals(&b, &f)));
        put("cards", &|| trader::cards(&b, &f, &trader::GOODS).iter().map(|c| json!([c.name, c.left, c.top, c.price, c.red, c.sold_out, c.grey, c.medal])).collect());
        put("asks", &|| json!(trader::asks(&b, &f)));
        put("green_medal", &|| if trader::asks(&b, &f) { (50..500).step_by(5).filter(|q| trader::medal_button(&b, &f, *q).is_some()).collect() } else { json!([]) });
        put("obstacles", &|| json!(obstacles::find(&b, &f)));
        put("obstacles_12", &|| json!(obstacles::find_sized(&b, &f, 1.12)));
        put("obstacles_09", &|| json!(obstacles::find_sized(&b, &f, 0.9)));
        put("remove", &|| json!(obstacles::word(&b, &f, "obstacle_remove_button", 0.75)));
        put("upgrade", &|| json!(obstacles::word(&b, &f, "info_upgrade_text", 0.8)));
        put("addwall", &|| json!(obstacles::word(&b, &f, "info_add_wall_text", 0.75)));
        put("assign", &|| json!(helpers::buttons(&f, helpers::ASSIGN)));
        put("confirm", &|| json!(helpers::buttons(&f, helpers::CONFIRM)));
        put("donate", &|| json!(donate::buttons(&f)));
        let open = donate::window_open(&f);
        put("window", &|| json!(open));
        put("coloured", &|| if open { json!(donate::coloured_cards(&f)) } else { json!([]) });
        put("named", &|| donate::buttons(&f).into_iter().map(|q| donate::names_what_it_wants(&b, &f, q)).collect());
        put("named2", &|| (200..800).step_by(40).map(|y| donate::names_what_it_wants(&b, &f, (500, y))).collect());
        put("slots", &|| Value::Object(["troop_dragon", "troop_edragon", "troop_balloon", "spell_rage", "spell_freeze", "siege_slammer", "troop_valkyrie"]
            .into_iter().filter(|_| open).map(|k| (k.to_string(), json!(donate::slot(&b, &f, k)))).collect()));
        put("chat", &|| json!(b.vision.best(&f, "chat_window", None).map(|h| (h.score, h.centre().0, h.centre().1))));
        out.insert("file".into(), p.into());
        out.insert("times".into(), times.into());
        println!("{}", Value::Object(out));
    });
}
