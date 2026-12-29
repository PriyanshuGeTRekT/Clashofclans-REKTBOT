//! What is read off saved pictures of the account list, one line of JSON each: `accounts <list of files> <folder for the
//! pictures of the names>`. A file that ends in .h264 or .mp4 is decoded, and its last picture is saved there.
use core3::{testing, Frame, Img};
use host::{accounts, video};
use serde_json::json;
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let [_, list, to] = &a[..] else { panic!("accounts <list of files> <folder>") };
    let b = testing::bot(testing::Fake::new(testing::plain([0; 3]), |_, _| {}), &[]);
    for (n, path) in std::fs::read_to_string(list).expect("list of files").lines().enumerate() {
        let start = std::time::Instant::now();
        let save = |img: &Img, name: String| img.save(&Path::new(to).join(name)).expect("saved");
        if path.ends_with(".h264") || path.ends_with(".mp4") {
            let img = std::fs::read(path).ok().and_then(|d| video::last_picture(&d));
            println!("{}", json!({"file": path, "size": img.as_ref().map(|i| (i.w, i.h)), "ms": start.elapsed().as_millis() as u64}));
            if let Some(i) = img {
                save(&i, format!("{n}.png"));
            }
            continue;
        }
        let Some(img) = Img::load(Path::new(path)) else { continue };
        let f = Frame::new(img);
        let shown = accounts::is_list(&b, &f);
        let found = if shown { accounts::on_list(&b, &f) } else { vec![] };
        println!("{}", json!({"file": path, "list": shown, "names": found.iter().map(|f| &f.name).collect::<Vec<_>>(),
            "sizes": found.iter().map(|f| (f.picture.w, f.picture.h)).collect::<Vec<_>>()}));
        for (i, f) in found.iter().enumerate() {
            save(&f.picture, format!("{n}-{i}.png"));
        }
    }
}
