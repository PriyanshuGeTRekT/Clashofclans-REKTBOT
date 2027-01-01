//! Updates from a server on this computer into a throw-away folder. This program also plays the installed program:
//! copies of it are updated, opened and closed for real.
use host::update::{self, package, Channel, Place, Way};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EXE: &str = if cfg!(windows) { "ClashRektBot.exe" } else { "ClashRektBot" };

fn main() {
    if std::env::args().nth(1).is_some_and(|a| a == "--apply-update") {
        update::at_start(); // the updater, does not come back
    }
    if std::env::var_os("CRB_FAKE_APP").is_some() { app() } else { checks() }
}

fn place(root: &Path) -> Place {
    let version = std::fs::read_to_string(root.join("VERSION")).unwrap().trim().to_string();
    Place { root: root.into(), version, program: root.join(EXE) }
}

/// The installed program: it does what files in its folder ask for.
fn app() {
    let exe = std::env::current_exe().unwrap();
    let root = exe.parent().unwrap();
    let (p, args) = (place(root), std::env::args().skip(1).collect::<Vec<_>>());
    p.at_start(&args);
    let mut heard = std::fs::OpenOptions::new().create(true).append(true).open(root.join("heard.txt")).unwrap();
    writeln!(heard, "{} {}", p.version, args.join(" ")).unwrap();
    if std::fs::read_to_string(root.join("runtime/assets/mood.txt")).unwrap() == "dead" {
        std::process::exit(3);
    }
    p.finish_after_start();
    let asked = |what: &str| std::fs::remove_file(root.join(what)).is_ok();
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if asked("do-close") {
            return;
        }
        if asked("do-update") {
            let r = p.check(Channel::Stable).unwrap().unwrap();
            let s = p.download(&r, &mut |_, _| true).unwrap();
            return p.install(&s, &["--autostart".into()]).unwrap();
        }
        if asked("do-undo") {
            return p.undo(&[]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

// ---- a small server ----

type Pages = Arc<Mutex<HashMap<String, (u16, String, Vec<u8>)>>>;

fn serve() -> (String, Pages) {
    let pages: Pages = Default::default();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (url, all) = (format!("http://{}", l.local_addr().unwrap()), pages.clone());
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let (mut line, mut rest) = (String::new(), String::new());
            let mut r = BufReader::new(s.try_clone().unwrap());
            let _ = r.read_line(&mut line);
            while r.read_line(&mut rest).is_ok_and(|n| n > 2) {
                assert!(!rest.to_lowercase().contains("referer") && !rest.contains("PriyanshuGeTRekT"), "{rest}");
                rest.clear();
            }
            let path = line.split(' ').nth(1).unwrap_or("").to_string();
            let (code, to, body) = all.lock().unwrap().get(&path).cloned().unwrap_or((404, String::new(), vec![]));
            let to = if to.is_empty() { to } else { format!("Location: {to}\r\n") };
            let _ = write!(s, "HTTP/1.1 {code} X\r\n{to}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).and_then(|_| s.write_all(&body));
        }
    });
    (url, pages)
}

// ---- the folders ----

fn put(root: &Path, rel: &str, text: &str) {
    std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
    std::fs::write(root.join(rel), text).unwrap();
}

fn get(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|_| "-".into())
}

/// A program folder of this version, with its package.
fn build(base: &Path, version: &str, mood: &str, files: &[(&str, &str)]) -> (PathBuf, PathBuf) {
    let dir = base.join(format!("made-{version}-{mood}"));
    std::fs::create_dir_all(&dir).unwrap();
    // some bytes behind its end make another program of it that still runs
    let mut exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    exe.extend(format!("{version} {mood}").bytes());
    std::fs::write(dir.join(EXE), exe).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join(EXE), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    put(&dir, "VERSION", version);
    put(&dir, "runtime/assets/mood.txt", mood);
    for (rel, text) in files {
        put(&dir, rel, text);
    }
    let zip = package::pack(&dir, EXE, &[], version, package::platform(), base).unwrap();
    (dir, zip)
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        if e.path().is_dir() { copy(&e.path(), &to.join(e.file_name())) } else { std::fs::copy(e.path(), to.join(e.file_name())).unwrap(); }
    }
}

struct Test {
    base: PathBuf,
    root: PathBuf,
    url: String,
    pages: Pages,
}

impl Test {
    /// Offer this package on the server; `change` can spoil what latest.json says.
    fn offer(&self, version: &str, zip: &Path, change: impl FnOnce(&mut Value)) {
        let name = zip.file_name().unwrap().to_string_lossy().into_owned();
        let e = package::entry(zip, &format!("{}/{name}", self.url)).unwrap();
        let mut all = json!({"schema": 1, "version": version, "notes": "better", "page": "https://example.org/", "min_version": "", "packages": {package::platform(): e}});
        change(&mut all);
        let mut p = self.pages.lock().unwrap();
        p.insert(format!("/{name}"), (200, String::new(), std::fs::read(zip).unwrap()));
        p.insert("/latest.json".into(), (200, String::new(), all.to_string().into_bytes()));
    }

    fn open(&self) {
        let mut c = core3::process::hidden(self.root.join(EXE));
        c.current_dir(&self.root);
        host::sys::spawn(c).unwrap();
    }

    fn ask(&self, what: &str) {
        put(&self.root, what, "");
    }

    /// Wait until so many starts were noted, and give them.
    fn heard(&self, count: usize) -> Vec<String> {
        let end = Instant::now() + Duration::from_secs(40);
        loop {
            let lines: Vec<String> = get(&self.root, "heard.txt").lines().map(|l| l.trim().to_string()).filter(|l| l != "-").collect();
            if lines.len() >= count || Instant::now() > end {
                return lines;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The updater is done and has said how it went.
    fn result(&self) -> (bool, String) {
        let end = Instant::now() + Duration::from_secs(40);
        let state = self.root.join(".crb/updates");
        while Instant::now() < end {
            if !["lock.json", "swap.json", "pending.json"].iter().any(|f| state.join(f).exists()) {
                if let Some(r) = place(&self.root).last_result() {
                    return (r.ok, r.message);
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("no result: {}", get(&state, "updater.log"));
    }

    fn close(&self) {
        self.ask("do-close");
        let end = Instant::now() + Duration::from_secs(10);
        while self.root.join("do-close").exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(30));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

const FILES: &[(&str, &str)] = &[("runtime/templates/a.png", "a1"), ("runtime/templates/b.png", "b1"), ("runtime/templates/both.png", "both1"),
    ("runtime/templates/gone.png", "gone1"), ("runtime/templates/gone mine.png", "gm1"), ("runtime/CSV/Attack/x.csv", "x1"), ("runtime/CSV/Attack/y.csv", "y1")];
const NEW_FILES: &[(&str, &str)] = &[("runtime/templates/a.png", "a2"), ("runtime/templates/b.png", "b1"), ("runtime/templates/both.png", "both2"),
    ("runtime/templates/new/c.png", "c2"), ("runtime/CSV/Attack/x.csv", "x2"), ("runtime/CSV/Attack/y.csv", "y2")];

fn checks() {
    let base = std::env::temp_dir().join(format!("crb-update-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let (url, pages) = serve();
    std::env::set_var("CRB_UPDATE_URL", format!("{url}/latest.json"));
    std::env::set_var("CRB_UPDATE_API", format!("{url}/releases"));
    std::env::set_var("CRB_SITE", format!("{url}/site"));
    let (old, _) = build(&base, "3.0.0", "good", FILES);
    let t = Test { root: base.join("installed here"), base, url, pages };
    copy(&old, &t.root);
    core3::paths::set(&t.root.join("runtime"), &t.root.join("runtime"));
    downloads(&t);
    std::env::set_var("CRB_FAKE_APP", "1");
    std::env::set_var("CRB_APP_DIR", t.root.join("runtime"));
    installs(&t);
    let _ = std::fs::remove_dir_all(&t.base);
    println!("update: all fine");
}

fn downloads(t: &Test) {
    let p = place(&t.root);
    let (_, zip) = build(&t.base, "3.0.1", "good", NEW_FILES);
    println!("test looking for a release");
    assert!(p.check(Channel::Stable).unwrap_err().contains("no release"));
    t.offer("3.0.0", &zip, |_| {});
    assert_eq!(p.check(Channel::Stable).unwrap(), None);
    t.offer("3.0.1", &zip, |v| v["min_version"] = json!("3.0.1"));
    let hand = |r: Option<update::Release>| matches!(r.unwrap().way, Way::ByHand(_));
    assert!(hand(p.check(Channel::Stable).unwrap()));
    t.offer("3.0.1", &zip, |v| v["packages"] = json!({"other-system": 1}));
    assert!(hand(p.check(Channel::Stable).unwrap()));
    std::fs::create_dir(t.root.join(".git")).unwrap();
    t.offer("3.0.1", &zip, |_| {});
    assert!(hand(p.check(Channel::Stable).unwrap()));
    std::fs::remove_dir(t.root.join(".git")).unwrap();
    let r = p.check(Channel::Stable).unwrap().unwrap();
    assert!(matches!(r.way, Way::Here(_)) && !r.quiet && r.notes == "better" && r.page.ends_with("/site/download"));

    println!("test a release without latest.json, and a preview");
    let name = package::file_name("3.0.1", package::platform());
    let asset = json!({"name": name, "browser_download_url": format!("{}/{name}", t.url), "size": zip.metadata().unwrap().len(), "digest": format!("sha256:{}", package::sha256_file(&zip).unwrap())});
    let release = json!({"tag_name": "v3.0.1", "body": "better", "html_url": "", "assets": [asset]});
    {
        let mut all = t.pages.lock().unwrap();
        all.insert("/latest.json".into(), (200, String::new(), b"<html>".to_vec()));
        all.insert("/releases/latest".into(), (200, String::new(), release.to_string().into_bytes()));
        let list = json!([{"tag_name": "v3.1.0-beta.1", "draft": true}, {"tag_name": "v3.0.0"}, release, {"tag_name": "v3.0.2-beta.1", "prerelease": true, "assets": []}]);
        all.insert("/releases?per_page=20".into(), (200, String::new(), list.to_string().into_bytes()));
    }
    assert_eq!(p.check(Channel::Stable).unwrap().unwrap().way, r.way);
    assert_eq!(p.check(Channel::Preview).unwrap().unwrap().version, "3.0.2-beta.1");

    println!("test the website first, and GitHub when it has not got it or has a wrong one");
    t.offer("3.0.1", &zip, |_| {});
    let r = p.check(Channel::Stable).unwrap().unwrap();
    let here = format!("/site/files/3.0.1/{name}");
    let kept = t.root.join(".crb/updates/downloads").join(&name);
    for (what, page) in [("good", Some((200, String::new(), std::fs::read(&zip).unwrap()))), ("wrong", Some((200, String::new(), vec![7; 5000]))), ("away", Some((302, "https://example.org/x.zip".into(), vec![]))), ("none", None)] {
        let github = t.pages.lock().unwrap().get(&format!("/{name}")).cloned();
        if what == "good" {
            t.pages.lock().unwrap().remove(&format!("/{name}")); // so it can only come from the website
        }
        match page {
            Some(x) => t.pages.lock().unwrap().insert(here.clone(), x),
            None => t.pages.lock().unwrap().remove(&here),
        };
        let _ = std::fs::remove_file(&kept);
        p.download(&r, &mut |_, _| true).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(package::sha256_file(&kept).unwrap(), package::sha256_file(&zip).unwrap(), "{what}");
        if let (Some(g), "good") = (github, what) {
            t.pages.lock().unwrap().insert(format!("/{name}"), g);
        }
    }
    println!("test the facts: GitHub's word counts, the website's when GitHub gives no answer");
    let facts = |version: &str, sha: &str| {
        let e = json!({"name": name, "url": format!("{}{here}", t.url), "size": zip.metadata().unwrap().len(), "sha256": sha});
        (200, String::new(), json!({"schema": 1, "version": version, "notes": "", "packages": {package::platform(): e}}).to_string().into_bytes())
    };
    let sha = package::sha256_file(&zip).unwrap();
    t.pages.lock().unwrap().insert("/site/updates/stable".into(), facts("9.9.9", &"0".repeat(64)));
    assert_eq!(p.check(Channel::Stable).unwrap().unwrap(), r, "a changed website is not believed");
    let github: Vec<_> = {
        let mut all = t.pages.lock().unwrap();
        all.insert("/site/updates/stable".into(), facts("3.0.1", &sha));
        all.insert(here.clone(), (200, String::new(), std::fs::read(&zip).unwrap()));
        ["/latest.json", "/releases/latest"].map(|k| (k, all.insert(k.into(), (503, String::new(), vec![])))).into()
    };
    let _ = std::fs::remove_file(&kept);
    let alone = p.check(Channel::Stable).unwrap().unwrap();
    p.download(&alone, &mut |_, _| true).unwrap();
    assert_eq!(package::sha256_file(&kept).unwrap(), sha);
    {
        let mut all = t.pages.lock().unwrap();
        for (k, v) in github {
            all.insert(k.into(), v.unwrap());
        }
        all.remove("/site/updates/stable");
        all.remove(&here);
    }
    let _ = std::fs::remove_file(&kept);
    let _ = std::fs::remove_dir_all(t.root.join(".crb/updates/staging-3.0.1"));

    println!("test downloads that must not be used");
    let refused = |what: &str, version: &str, zip: &Path, change: &dyn Fn(&mut Value)| {
        t.offer(version, zip, |v| change(&mut v["packages"][package::platform()]));
        let r = p.check(Channel::Stable).unwrap().unwrap();
        let why = p.download(&r, &mut |_, _| true).unwrap_err();
        assert!(why.contains(what), "{why} should say {what}");
        let left: Vec<_> = std::fs::read_dir(t.root.join(".crb/updates")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().contains("staging")).collect();
        assert!(left.is_empty(), "{left:?}");
    };
    refused("damaged", "3.0.1", &zip, &|p| p["sha256"] = json!("0".repeat(64)));
    refused("bigger", "3.0.1", &zip, &|p| p["size"] = json!(1000));
    refused("incomplete", "3.0.1", &zip, &|p| p["size"] = json!(p["size"].as_u64().unwrap() + 1));
    refused("big", "3.0.1", &zip, &|p| p["size"] = json!(500 * 1024 * 1024));
    refused("only GitHub", "3.0.1", &zip, &|p| p["url"] = json!("http://192.0.2.1/x.zip"));
    t.pages.lock().unwrap().insert("/away".into(), (302, "https://example.org/x.zip".into(), vec![]));
    refused("only GitHub", "3.0.1", &zip, &|p| p["url"] = json!(format!("{}/away", t.url)));
    refused("error 404", "3.0.1", &zip, &|p| p["url"] = json!(format!("{}/nothing", t.url)));
    refused("not 3.0.9", "3.0.9", &zip, &|_| {});
    let spoil = |name: &str, change: &dyn Fn(&mut Value), extra: &[(&str, &str)]| {
        let bad = t.base.join(format!("{name}.zip"));
        let mut from = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        let mut to = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        let how = zip::write::SimpleFileOptions::default();
        for i in 0..from.len() {
            let mut f = from.by_index(i).unwrap();
            let (n, mut d) = (f.name().unwrap().to_string(), vec![]);
            std::io::Read::read_to_end(&mut f, &mut d).unwrap();
            if n == package::LIST {
                let mut v: Value = serde_json::from_slice(&d).unwrap();
                change(&mut v);
                d = v.to_string().into_bytes();
            }
            to.start_file(n, how).unwrap();
            to.write_all(&d).unwrap();
        }
        for (n, d) in extra {
            to.start_file(*n, how).unwrap();
            to.write_all(d.as_bytes()).unwrap();
        }
        to.finish().unwrap();
        bad
    };
    let good = |_: &mut Value| {};
    refused("not in its list", "3.0.1", &spoil("extra", &good, &[("runtime/templates/z.png", "z")]), &|_| {});
    refused("outside", "3.0.1", &spoil("up", &|v| v["files"]["../evil.txt"] = json!({"sha256": "00", "size": 1}), &[("../evil.txt", "z")]), &|_| {});
    refused("outside", "3.0.1", &spoil("settings", &|v| v["files"]["runtime/profiles/config.json"] = json!({"sha256": "00", "size": 1}), &[]), &|_| {});
    refused("missing", "3.0.1", &spoil("lost", &|v| v["files"]["runtime/templates/q.png"] = json!({"sha256": "00", "size": 1}), &[]), &|_| {});
    refused("damaged", "3.0.1", &spoil("wrong", &|v| v["files"]["VERSION"]["sha256"] = json!("00"), &[]), &|_| {});
    refused("it is for", "3.0.1", &spoil("system", &|v| v["platform"] = json!("amiga"), &[]), &|_| {});
    assert!(!t.base.join("evil.txt").exists() && !t.root.join("evil.txt").exists());

    println!("test a download that is cancelled, and one that works");
    let link = format!("{}/{name}", t.url);
    t.offer("3.0.1", &zip, |v| v["packages"][package::platform()]["url"] = json!(format!("{}/moved", t.url)));
    t.pages.lock().unwrap().insert("/moved".into(), (302, link, vec![]));
    let r = p.check(Channel::Stable).unwrap().unwrap();
    assert_eq!(p.download(&r, &mut |done, _| done < 300_000).unwrap_err(), "cancelled");
    let mut last = (0, 0);
    p.download(&r, &mut |a, b| { last = (a, b); true }).unwrap();
    assert!(last.0 == last.1 && last.0 == zip.metadata().unwrap().len());
}

fn installs(t: &Test) {
    let root = &t.root;
    println!("test an update that works");
    put(root, "runtime/profiles/config.json", "mine");
    for (rel, text) in [("runtime/templates/b.png", "b mine"), ("runtime/templates/both.png", "both mine"), ("runtime/templates/gone mine.png", "gm mine"), ("runtime/CSV/Attack/x.csv", "x mine")] {
        put(root, rel, text);
    }
    let zip = t.base.join(package::file_name("3.0.1", package::platform()));
    t.offer("3.0.1", &zip, |_| {});
    t.open();
    assert_eq!(t.heard(1), ["3.0.0"]);
    t.ask("do-update");
    assert_eq!(t.heard(2)[1..], ["3.0.1 --autostart"], "{}", get(root, ".crb/updates/updater.log"));
    assert_eq!(t.result(), (true, "Updated from 3.0.0 to 3.0.1".into()));
    let now = |want: &[(&str, &str)]| want.iter().for_each(|(rel, text)| assert_eq!(get(root, rel), *text, "{rel}"));
    let updated = [("VERSION", "3.0.1"), ("runtime/templates/a.png", "a2"), ("runtime/templates/b.png", "b mine"), ("runtime/templates/both.png", "both2"),
        ("runtime/templates/gone.png", "-"), ("runtime/templates/gone mine.png", "gm mine"), ("runtime/templates/new/c.png", "c2"),
        ("runtime/CSV/Attack/x.csv", "x mine"), ("runtime/CSV/Attack/y.csv", "y2"), ("runtime/profiles/config.json", "mine")];
    now(&updated);
    assert_eq!(package::sha256_file(&root.join(EXE)).unwrap(), package::sha256_file(&t.base.join("made-3.0.1-good").join(EXE)).unwrap());
    assert!(place(root).last_result().is_none(), "told once");
    let journal = get(root, ".crb/updates/backup/info.json");

    println!("test going back");
    assert_eq!(place(root).undo_available().as_deref(), Some("3.0.0"));
    t.ask("do-undo");
    assert_eq!(t.heard(3)[2..], ["3.0.0"]);
    assert_eq!(t.result(), (true, "Went back from 3.0.1 to 3.0.0".into()));
    let before = [("VERSION", "3.0.0"), ("runtime/templates/a.png", "a1"), ("runtime/templates/both.png", "both mine"), ("runtime/templates/gone.png", "gone1"),
        ("runtime/templates/new/c.png", "-"), ("runtime/CSV/Attack/x.csv", "x mine"), ("runtime/CSV/Attack/y.csv", "y1"), ("runtime/profiles/config.json", "mine")];
    now(&before);
    assert!(place(root).check(Channel::Stable).unwrap().unwrap().quiet, "not offered again by itself");
    assert_eq!(place(root).undo_available(), None);

    println!("test a version that does not start");
    let (_, dead) = build(&t.base, "3.0.2", "dead", NEW_FILES);
    t.offer("3.0.2", &dead, |_| {});
    t.ask("do-update");
    assert_eq!(t.heard(5)[3..], ["3.0.2 --autostart", "3.0.0 --autostart"]);
    let (ok, why) = t.result();
    assert!(!ok && why.contains("closed while starting") && why.contains("3.0.0 was put back"), "{why}");
    now(&before);
    assert!(place(root).check(Channel::Stable).unwrap().unwrap().quiet);

    println!("test updates that were cut off");
    let cut = |t: &Test, change: &dyn Fn(&mut Value)| {
        // as the updater leaves it when the power goes
        let mut j: Value = serde_json::from_str(&journal).unwrap();
        change(&mut j);
        put(&t.root, ".crb/updates/swap.json", &j.to_string());
        t.open();
    };
    let again = |t: &Test, starts: usize| {
        t.offer("3.0.1", &zip, |_| {});
        t.ask("do-update");
        assert_eq!(t.heard(starts)[starts - 1], "3.0.1 --autostart");
        assert!(t.result().0);
        t.close();
    };
    again(t, 6);
    cut(t, &|j| j["opened"] = json!(false)); // all files are in place, nothing was opened
    assert_eq!(t.heard(7)[6..], ["3.0.0"]);
    assert!(t.result().1.contains("was cut off"));
    now(&before);
    again(t, 8);
    let saved = root.join(".crb/updates/backup/files");
    for rel in ["VERSION", "runtime/templates/a.png"] {
        std::fs::rename(saved.join(rel), root.join(rel)).unwrap(); // these were not moved yet
    }
    put(root, "runtime/templates/a.png.crb-new", "a");
    cut(t, &|j| j["opened"] = json!(false));
    assert_eq!(t.heard(9)[8..], ["3.0.0"]);
    now(&before);
    assert!(!root.join("runtime/templates/a.png.crb-new").exists());
    t.result();
    again(t, 10);
    cut(t, &|j| j["opened_at"] = json!(0)); // opened, but the updater never saw its window: one more try
    assert_eq!(t.heard(11)[10..], ["3.0.1"]);
    assert_eq!(t.result(), (true, "Updated from 3.0.0 to 3.0.1".into()));
    t.close();
    cut(t, &|j| j["starts"] = json!(1)); // and that try failed too
    assert_eq!(t.heard(12)[11..], ["3.0.0"]);
    now(&before);
    t.result();
    t.close();
}
