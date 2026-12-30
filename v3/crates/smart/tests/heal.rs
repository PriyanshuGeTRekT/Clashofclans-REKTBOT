//! Works on its own copy of the pictures: healing writes into the templates folder.
use core3::testing::*;
use core3::{ocr, paths, Frame};
use smart::heal;

fn word(text: &str, x: i32) -> ocr::Word {
    ocr::Word { text: text.into(), conf: 90.0, x, y: 10, w: 40, h: 20, line: (0, 0, 0) }
}

#[test]
fn words_must_all_be_there() {
    let seen = [word("returm", 10), word("home", 60), word("player", 200)];
    assert_eq!(heal::find_words(&seen, &["return", "home"], 0.75), Some((10, 10, 100, 30)));
    assert_eq!(heal::find_words(&seen, &["try", "again"], 0.75), None);
    assert_eq!(heal::find_words(&seen, &["later"], 0.9), None, "Player is not Later");
}

#[test]
fn a_redrawn_button_is_learned_again() {
    let b = bot(Fake::new(home(), |_, _| {}), &[]);
    let Some(tesseract) = ocr::program() else { return }; // not on this computer
    let old = std::env::var_os("PATH").unwrap();
    let path = std::env::split_paths(&old).chain([tesseract.parent().unwrap().into()]);
    std::env::set_var("PATH", std::env::join_paths(path).unwrap());
    let dir = paths::data("app");
    let file = dir.join("templates/home/return_home.png");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"old").unwrap();
    let mut s = plain([70, 90, 70]);
    put(&mut s, "return_home", (800, 770));
    let f = Frame::new(s);
    paths::set(&dir, &paths::data(""));
    let other = b.vision.get("okay_button").unwrap().img.clone();
    b.vision.learn("return_home", other);
    assert!(b.vision.find(&f, "return_home", 0.8, None).is_none());
    if heal::locate(&f, "return_home").is_none() {
        // Tesseract 4 (Ubuntu 22.04) can't read the letters of the game on this button, 5 can
        let out = core3::process::output({ let mut c = core3::process::hidden(&tesseract); c.arg("--version"); c }, None, 20.0);
        assert!(String::from_utf8_lossy(&out.unwrap().1).starts_with("tesseract 4"), "the words are there");
        assert!(!heal::heal(&b, &f, "return_home") && std::fs::read(&file).unwrap() == b"old", "the picture stays as it is");
        return;
    }
    assert!(heal::heal(&b, &f, "return_home"));
    let at = b.vision.find(&f, "return_home", 0.95, None).unwrap();
    assert!(near(at, (800, 770), 25), "{at:?}");
    assert!(core3::Img::load(&file).is_some(), "the new picture takes the place of the old one");
    let backup = std::fs::read_dir(paths::data("logs/selfheal_backup")).unwrap().flatten().next().unwrap().path();
    assert_eq!(std::fs::read(backup).unwrap(), b"old");
    assert!(!heal::heal(&b, &f, "return_home"), "at most once in five minutes");
    assert!(!heal::heal(&b, &f, "magic_items"), "no words on that one");
}
