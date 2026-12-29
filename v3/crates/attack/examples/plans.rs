//! What is planned without a game: script lines, spell places, Loot Maxxing's places and waves, as JSON.
//! `plans <file with red lines: one JSON list of 4 x 48 depths per line>`
use attack::{around, csv, geometry, redline::RedLine, script, spells, waves};
use serde_json::{json, Value};

fn main() {
    let reds: Vec<RedLine> = std::fs::read_to_string(std::env::args().nth(1).expect("file")).expect("file").lines()
        .map(|l| { let v: Vec<Vec<f64>> = serde_json::from_str(l).expect("depths"); RedLine(v.try_into().expect("4 edges")) }).collect();
    let mut out = vec![];
    for name in csv::names() {
        let s = csv::load(&name).expect("script");
        for main in 0..4 {
            for (d, pick) in ["low", "high", "middle"].iter().zip([0, 2, 1]) {
                for (r, red) in std::iter::once(None).chain(reds.iter().map(Some)).enumerate() {
                    let mut dice = |a: i64, b: i64| if pick == 1 { (a + b).div_euclid(2) } else if pick == 0 { a } else { b };
                    let l = script::lines(&s, main, red, &mut dice);
                    let drops: Vec<Value> = s.lines.iter().filter_map(|x| {
                        let script::Line::Drop(x) = x else { return None };
                        let n = x.count.pick(&mut dice);
                        let at: Vec<_> = x.split(n).into_iter().flat_map(|(i, n)| {
                            x.lines.iter().filter_map(|k| script::place(l.near.get(k)?, i)).map(move |p| (p, n)).collect::<Vec<_>>()
                        }).filter(|p| p.1 > 0).collect();
                        Some(json!([x.troop, at]))
                    }).collect();
                    out.push(json!({"csv": [name, script::side_name(main), d, r], "near": l.near, "far": l.far, "drops": drops}));
                }
            }
        }
    }
    let names = ["rage", "clone", "freeze", "jump", "equake", "bats", "revive", "overgrowth", "unknown"];
    for th in [(800, 430), (500, 300), (1100, 600), (700, 660), (900, 120), (300, 440)] {
        let side = geometry::SIDES[geometry::nearest_side(th, &geometry::SIDES)];
        let centre = geometry::nearest(th, side, 160.0);
        for n in names {
            let at: Vec<_> = (0..6).flat_map(|c| [0.0, 5.0, 12.0, 30.0].map(|t| spells::target(&format!("spell_{n}"), c, t, centre, th))).collect();
            out.push(json!({"spell": [th, n], "centre": centre, "at": at}));
        }
        let rows: Vec<_> = [1, 2, 9, 25].map(|n| geometry::free_row(side, centre, 320.0, n)).to_vec();
        out.push(json!({"row": th, "at": rows, "out": geometry::further_out(side, 30.0)}));
    }
    for n in [1, 2, 3, 7, 11, 17, 40] {
        let at = around::spread(&around::way_round(false), n, false);
        let drops: Vec<_> = at.iter().map(|p| geometry::whole(*p)).collect();
        let spells: Vec<_> = [1, 2, 3, 5, 8].map(|k| around::on_troops(&drops, k, 125.0)).to_vec();
        out.push(json!({"spread": n, "at": at, "spells": spells}));
    }
    out.push(json!({"heroes": around::hero_places(&["hero_queen", "hero_king", "hero_warden", "hero_prince", "hero_rc"], false)}));
    for (count, keep, main_first) in [(2, 0, true), (3, 10, false), (4, 30, true)] {
        let g = |n: usize, main| waves::Group { card: n, main, at: (0..n).collect::<Vec<usize>>() };
        let (w, k) = waves::plan(vec![g(1, false), g(11, false), g(17, true), g(0, false)], waves::Waves { count, pause: 1.0, keep, main_first });
        let show = |g: &waves::Group<usize, usize>| json!([g.card, g.at]);
        out.push(json!({"waves": [count, keep, main_first], "now": w.iter().map(|w| w.iter().map(show).collect::<Vec<_>>()).collect::<Vec<_>>(), "kept": k.iter().map(show).collect::<Vec<_>>()}));
    }
    println!("{}", out.iter().map(Value::to_string).collect::<Vec<_>>().join("\n"));
}
