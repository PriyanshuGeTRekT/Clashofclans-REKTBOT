//! What the smart features read off saved screens, one line of JSON per picture: `smart_readings <list of files> [ocr] [levels folder]`.
use core3::{Frame, Img, Vision};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = Vision::new();
    let ocr = a.iter().any(|x| x == "ocr");
    let levels = a.get(3).and_then(|p| smart::townhall::Levels::load(std::path::Path::new(p)));
    let list = std::fs::read_to_string(&a[1]).expect("list of files");
    let look = |p: &str| {
        let img = Img::load(std::path::Path::new(p))?;
        let f = Frame::new(img);
        let mut j = json!({"file": p, "cross": smart::lost::close_cross(&f), "fill": v.storage_fill(&f).map(|x| x >= 0.985)});
        if ocr {
            j["safe"] = json!(smart::lost::safe_button(&f));
            j["heal"] = ["army_button", "attack_button", "build_button", "shop_button_home", "return_home", "end_battle", "surrender_battle", "next_button", "okay_button"]
                .iter().map(|k| json!(smart::heal::locate(&f, k))).collect();
        }
        if let (Some(l), Some((name, at, _))) = (&levels, levels.as_ref().and_then(|_| v.townhall(&f))) {
            let r = l.classify(&f, at);
            j["th"] = json!([name, at, r.map(|r| json!([r.level, r.best, (r.score * 1000.0).round() / 1000.0, (r.lead * 1000.0).round() / 1000.0]))]);
        }
        Some(j.to_string())
    };
    let (next, files) = (std::sync::atomic::AtomicUsize::new(0), list.lines().collect::<Vec<_>>());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| while let Some(p) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                if let Some(line) = look(p) {
                    println!("{line}");
                }
            });
        }
    });
}
