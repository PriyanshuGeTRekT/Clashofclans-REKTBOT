//! Real processes, but no game and no emulator: this program also plays the extra bots, when the farm starts it.
use core3::{paths, Config};
use host::farm::{self, Farm, Outcome};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn main() {
    match std::env::var_os("CRB_INSTANCE_DIR") {
        Some(dir) => extra_bot(Path::new(&dir)),
        None => checks(),
    }
}

/// Notes what it hears. With a file `deaf` in its folder it does not listen.
fn extra_bot(dir: &Path) {
    let note = |text: &str| {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("heard.txt")).unwrap();
        writeln!(f, "{text}").unwrap();
    };
    note(format!("open {}", std::env::args().skip(1).collect::<Vec<_>>().join(" ")).trim());
    assert_eq!(paths::data(""), dir.join(""));
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if let Some(word) = farm::take_command().filter(|_| !dir.join("deaf").exists()) {
            note(&word);
            if word == "close" {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

struct Test {
    farm: Farm,
    root: PathBuf,
}

impl Test {
    fn new(name: &str) -> Test {
        println!("test {name}");
        let root = std::env::temp_dir().join(format!("crb-farm-{}", std::process::id())).join(name.replace(' ', "-"));
        std::fs::create_dir_all(root.join("templates")).unwrap();
        paths::set(&root, &root);
        Test { farm: Farm::default(), root }
    }

    fn settings(list: &str) -> Config {
        let mut c = Config::default();
        for (k, v) in [("SMART_FARM_INSTANCES", json!(list)), ("EMULATOR_PORT", json!("5555")), ("EMULATOR_SELECTION", json!("other")),
            ("SMART_WEB_ENABLED", json!(true)), ("MULTI_VILLAGE_ENABLED", json!(true)), ("UPGRADE_WALLS", json!(true))] {
            c.set(k, v);
        }
        c
    }

    fn launch(&self, list: &str) -> Vec<Outcome> {
        self.farm.launch(&Self::settings(list), false, true).into_iter().map(|r| r.1).collect()
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.root.join("instances").join(name)
    }

    /// The first `count` things this bot noted.
    fn heard(&self, name: &str, count: usize) -> Vec<String> {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let text = std::fs::read_to_string(self.dir(name).join("heard.txt")).unwrap_or_default();
            let lines: Vec<String> = text.lines().map(String::from).collect();
            if lines.len() >= count || Instant::now() > end {
                return lines;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn setting(&self, name: &str, key: &str) -> Value {
        serde_json::from_slice::<Value>(&std::fs::read(self.dir(name).join("profiles/config.json")).unwrap()).unwrap()[key].clone()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.farm.close_within(1.0);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn pid(o: &Outcome) -> u32 {
    match o {
        Outcome::Started(p) | Outcome::AlreadyRunning(p) => *p,
        Outcome::Not(why) => panic!("{why}"),
    }
}

fn checks() {
    let names = |list: &str| farm::parse(list).0.into_iter().map(|e| (e.name, e.port)).collect::<Vec<_>>();
    let pair = |n: &str, p| (n.to_string(), p);
    assert_eq!(names("second=5557, Mumu Player 12=16416; bad"), [pair("second", 5557), pair("Mumu_Player_12", 16416)]);
    assert_eq!(names("LDPlayer=5557, ldplayer=5559\nLDPlayer=5561"), [pair("LDPlayer", 5557), pair("ldplayer_2", 5559), pair("LDPlayer_3", 5561)]);
    assert_eq!(names("../../x=5557, =5, 日本=5559, a=99999"), [pair("x", 5557), pair("emulator3", 5559)]);
    assert_eq!(farm::parse("bad, a=5557").1, ["bad"]);

    let t = Test::new("start stop start close");
    let first = t.launch("a=5557, b=5559");
    assert!(first.iter().all(|o| matches!(o, Outcome::Started(_))), "{first:?}");
    assert_eq!(t.heard("a", 1), ["open --autostart"]);
    t.heard("b", 1);
    assert_eq!(farm::ports(), [5557, 5559].into());
    assert_eq!(t.farm.stop_all(), ["a", "b"]);
    assert_eq!(t.heard("a", 2)[1..], ["stop"]);
    let again = t.launch("a=5557, b=5559");
    assert_eq!(again, [Outcome::AlreadyRunning(pid(&first[0])), Outcome::AlreadyRunning(pid(&first[1]))], "the same bots go on");
    assert_eq!(t.heard("b", 3)[1..], ["stop", "start"]);
    assert_eq!(t.setting("a", "EMULATOR_PORT"), "5557");
    assert_eq!((t.setting("a", "MULTI_VILLAGE_ENABLED"), t.setting("a", "SMART_WEB_ENABLED"), t.setting("a", "UPGRADE_WALLS")), (json!(false), Value::Null, json!(true)));
    t.farm.close_all();
    assert_eq!(t.heard("a", 4).last().unwrap(), "close");
    assert!(farm::running().is_empty());
    drop(t);

    let t = Test::new("a main bot that was opened again knows its bots");
    let one = pid(&t.launch("a=5557")[0]);
    t.heard("a", 1);
    let new = Farm::default();
    assert_eq!(new.launch(&Test::settings("a=5557"), false, false)[0].1, Outcome::AlreadyRunning(one));
    std::env::set_var("CRB_INSTANCE_DIR", t.dir("b"));
    assert!(t.farm.stop_all().is_empty(), "an extra bot is not in charge");
    std::env::remove_var("CRB_INSTANCE_DIR");
    assert_eq!(farm::running(), ["a"]);
    // without a window is another way to run: closed and opened again
    let web = t.farm.launch(&Test::settings("a=5557"), true, true);
    assert_ne!(pid(&web[0].1), one);
    assert_eq!(t.heard("a", 3)[1..], ["close", "open --autostart --headless --web-port 8766"]);
    drop(t);

    let t = Test::new("the number of an ended bot was given to another program");
    std::fs::create_dir_all(t.dir("a")).unwrap();
    std::fs::write(t.dir("a").join("running"), json!({"pid": std::process::id(), "port": "5557", "created": 1.0}).to_string()).unwrap();
    assert!(farm::running().is_empty());
    assert!(matches!(t.launch("a=5557")[0], Outcome::Started(_)));
    drop(t);

    let t = Test::new("one bot per emulator");
    let out = t.launch("main=5555, a=5557, same=5557");
    assert!(matches!(out[..], [Outcome::Not(_), Outcome::Started(_), Outcome::Not(_)]), "{out:?}");
    assert_eq!(farm::running(), ["a"]);
    drop(t);

    let t = Test::new("a changed port");
    t.launch("a=5557");
    t.heard("a", 1);
    std::fs::write(t.dir("a/profiles").join("config.json"), json!({"MULTI_VILLAGE_ENABLED": true, "EMULATOR_PORT": "5557"}).to_string()).unwrap();
    assert!(matches!(t.launch("a=5561")[0], Outcome::Started(_)));
    assert_eq!(t.heard("a", 3), ["open --autostart", "close", "open --autostart"]);
    assert_eq!((t.setting("a", "EMULATOR_PORT"), t.setting("a", "MULTI_VILLAGE_ENABLED")), (json!("5561"), json!(true)), "its own settings stay");
    drop(t);

    let t = Test::new("deaf bots");
    let one = pid(&t.launch("a=5557")[0]);
    t.heard("a", 1);
    std::fs::write(t.dir("a").join("deaf"), "").unwrap();
    let start = Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| t.farm.close_within(1.5));
        std::thread::sleep(Duration::from_millis(300));
        // Start while the old one still closes: it waits, then opens a new one
        let two = t.launch("a=5557");
        assert!(matches!(two[0], Outcome::Started(p) if p != one), "{two:?}");
    });
    assert!(start.elapsed().as_secs_f64() < 8.0);
    assert_eq!(farm::running(), ["a"]);
    // and Stop during that wait: nothing is opened at all
    std::thread::scope(|s| {
        s.spawn(|| t.farm.close_within(1.5));
        std::thread::sleep(Duration::from_millis(300));
        let late = s.spawn(|| t.launch("a=5557, b=5559"));
        std::thread::sleep(Duration::from_millis(300));
        t.farm.stop_all();
        assert_eq!(late.join().unwrap(), []);
    });
    assert!(farm::running().is_empty());
    drop(t);
    println!("farm: all fine");
}
