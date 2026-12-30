//! What is read off saved screens of the Build menu, one line of JSON per picture: `look <list of files> [words]`.
use core3::testing::{bot, plain, Fake};
use core3::{Bot, Frame, Img};
use serde_json::{json, Value};
use village::{builder, menu, reading, timers, walls, window, Bar};

fn look(b: &Bot, path: &str, words: bool) -> Option<Value> {
    let img = Img::load(std::path::Path::new(path))?;
    if (img.w, img.h) != (1600, 900) {
        return None;
    }
    let f = Frame::new(img);
    let tabs = [menu::Tab::Builders, menu::Tab::Lab, menu::Tab::Equipment, menu::Tab::Pets, menu::Tab::Master, menu::Tab::StarLab];
    let open = menu::is_open(b, &f);
    let mut j = json!({"file": path, "open": open, "window": window::is_open(b, &f), "confirm": window::confirm_button(b, &f),
        "pair": village::find_pair(&f).map(|p| json!([p.tick, p.cross]))});
    j["bb"] = json!(builder::on_it(b, &f));
    if b.vision.find(&f, "bb_surrender_btn", 0.8, (0, 520, 620, 800)).or(b.vision.find(&f, "bb_end_battle_btn", 0.8, (0, 520, 620, 800))).is_some() {
        let bar = Bar::read(&f);
        j["bar"] = json!([bar.waiting(), bar.deployed(), bar.waiting().iter().map(|x| bar.count(b, *x)).collect::<Vec<_>>()]);
    }
    if open {
        j["running"] = json!(timers::rows(&f).iter().map(|r| json!([r, timers::time_left(&f, *r)])).collect::<Vec<_>>());
        j["tab"] = json!(tabs.iter().filter(|t| t.is_shown(&f)).map(|t| t.name()).collect::<Vec<_>>());
        j["free"] = json!(tabs[..4].iter().map(|t| t.free(&f)).collect::<Vec<_>>());
        j["cards"] = json!(menu::cards(&f).iter().map(|c| json!([c.top, c.bottom, c.price(&f), c.affordable(&f),
            c.loot(&f).map(|l| l.name()), menu::is_new(&f, *c), if words { c.title(&f) } else { String::new() }])).collect::<Vec<_>>());
        j["loot"] = json!([walls::loot_beside_menu(b, &f, reading::Loot::Gold), walls::loot_beside_menu(b, &f, reading::Loot::Elixir)]);
        j["walls"] = json!(walls::rows(b, &f).iter().map(|r| json!([r.at, r.loot.map(|l| l.name()), r.price, r.affordable, walls::is_selected(&f, *r)])).collect::<Vec<_>>());
    }
    let p = walls::Panel::read(b, &f);
    if !p.is_empty() || p.others > 0 {
        j["panel"] = json!({"more": p.more, "add10": p.add10, "add1": p.add1, "remove": p.remove, "others": p.others,
            "pay": p.pay.iter().map(|x| json!([x.loot.name(), x.at, x.total, x.red])).collect::<Vec<_>>(), "level": walls::level(b, &f)});
    }
    if words && window::is_open(b, &f) {
        let s = window::status(&f);
        j["status"] = json!([format!("{:?}", s.state).to_lowercase(), s.detail, s.goal]);
        j["pays"] = json!(window::confirm_button(b, &f).and_then(|at| window::pays_with(&f, at)).map(|l| l.name()));
        j["title"] = json!(window::title(&f));
    }
    Some(j)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let list = std::fs::read_to_string(&a[1]).expect("list of files");
    let words = a.get(2).is_some_and(|w| w == "words");
    let b = bot(Fake::new(plain([0; 3]), |_, _| {}), &[]);
    for path in list.lines() {
        if let Some(j) = look(&b, path, words) {
            println!("{j}");
        }
    }
}
