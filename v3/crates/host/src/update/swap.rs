//! Putting an update in place. Every file is moved, never written over, and `journal.json` says beforehand which ones:
//! whatever happens in between, power cut included, the old version can be put together again.
use super::{package, read_json, write_json, Place, Staged};
use crate::sys;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MARK: &str = "--apply-update";
/// Set for a version the updater opened: it is watched.
const LAUNCHED: &str = "CRB_UPDATE_LAUNCHED";
const APP_CLOSES: f64 = 90.0;
const WINDOW_OPENS: f64 = 150.0;
const JOURNAL: &str = "swap.json";

/// How an update went.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub from: String,
    pub to: String,
    pub message: String,
}

/// A file that changes: where it is, what it becomes (None: it goes), and whether there was one before.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    rel: String,
    new: Option<String>,
    had: bool,
    runs: bool,
}

struct Journal {
    /// going back to the version before
    undo: bool,
    from: String,
    to: String,
    args: Vec<String>,
    staged: PathBuf,
    /// the files are in place and the new version was opened
    opened: bool,
    opened_at: f64,
    /// how often the new version was opened without the updater watching
    starts: u64,
    items: Vec<Item>,
}

impl Journal {
    fn json(&self) -> Value {
        let items: Vec<Value> = self.items.iter().map(|i| json!([i.rel, i.new, i.had, i.runs])).collect();
        json!({"undo": self.undo, "from": self.from, "to": self.to, "args": self.args, "staged": self.staged, "opened": self.opened,
            "opened_at": self.opened_at, "starts": self.starts, "items": items})
    }

    fn read(path: &Path) -> Option<Journal> {
        let v = read_json(path);
        let word = |v: &Value| v.as_str().map(String::from);
        Some(Journal {
            undo: v["undo"] == true, from: word(&v["from"])?, to: word(&v["to"])?, args: v["args"].as_array()?.iter().filter_map(word).collect(),
            staged: word(&v["staged"])?.into(), opened: v["opened"] == true, opened_at: v["opened_at"].as_f64()?, starts: v["starts"].as_u64()?,
            items: v["items"].as_array()?.iter().map(|i| {
                let rel = word(&i[0]).filter(|r| package::is_safe(r))?;
                Some(Item { rel, new: word(&i[1]), had: i[2] == true, runs: i[3] == true })
            }).collect::<Option<_>>()?,
        })
    }
}

/// A virus scanner or a viewer can hold a file for a moment.
fn stubborn(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..19 {
        if f().is_ok() {
            return Ok(());
        }
        sys::nap(0.25);
    }
    f()
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(end);
    path.with_file_name(name)
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to.parent().unwrap_or(Path::new(".")))?;
    stubborn(|| std::fs::rename(from, to))
}

/// Take a file away. A running program can't be deleted on Windows, only moved.
fn take_away(path: &Path) -> std::io::Result<()> {
    if !path.exists() || std::fs::remove_file(path).is_ok() {
        return Ok(());
    }
    let aside = beside(path, ".crb-old");
    let _ = std::fs::remove_file(&aside);
    move_file(path, &aside)
}

impl Place {
    fn saved(&self, rel: &str) -> PathBuf {
        self.file("backup/files").join(rel)
    }

    fn save_journal(&self, j: &Journal) -> std::io::Result<()> {
        let path = self.file(JOURNAL);
        write_json(&path, &j.json())?;
        std::fs::OpenOptions::new().write(true).open(path)?.sync_all()
    }

    fn mark_bad(&self, version: &str, why: &str) {
        let mut all = read_json(&self.file("bad_versions.json")).as_object().cloned().unwrap_or_default();
        all.insert(version.into(), json!(why));
        let _ = write_json(&self.file("bad_versions.json"), &all.into());
    }

    fn result(&self, j: &Journal, ok: bool, message: &str) {
        self.note(&format!("{}{message}", if ok { "" } else { "FAILED: " }));
        let _ = write_json(&self.file("last_result.json"), &json!({"op": if j.undo { "rollback" } else { "update" }, "from": j.from, "to": j.to, "ok": ok,
            "message": message, "at": sys::now(), "shown": false}));
    }

    pub fn last_result(&self) -> Option<Outcome> {
        let mut v = read_json(&self.file("last_result.json"));
        let word = |v: &Value, k: &str| v[k].as_str().map(String::from);
        let out = Outcome { ok: v["ok"] == true, from: word(&v, "from")?, to: word(&v, "to")?, message: word(&v, "message")? };
        if v["shown"] == true {
            return None;
        }
        v["shown"] = json!(true);
        let _ = write_json(&self.file("last_result.json"), &v);
        Some(out)
    }

    /// Which files change. A file this computer changed stays when the release did not change it, and attack scripts
    /// that were changed here always stay.
    fn plan(&self, staged: &Path) -> Result<Vec<Item>, String> {
        let new = package::List::of(staged).ok_or("the update has no list of files")?;
        new.verify(staged)?;
        let old = package::List::of(&self.root).unwrap_or_default();
        let program = self.program.strip_prefix(&self.root).map_err(|_| "the program is not in its own folder")?.to_string_lossy().replace('\\', "/");
        let now = |rel: &str| package::sha256_file(&self.root.join(rel)).ok();
        let mut items = vec![];
        for f in &new.files {
            let own = f.rel == new.program;
            let rel = if own { program.clone() } else { f.rel.clone() };
            let (here, before) = (now(&rel), old.find(&rel).map(|e| &e.sha256));
            let changed_here = !own && here.is_some() && before.is_some() && here.as_ref() != before;
            if here.as_ref() == Some(&f.sha256) || (changed_here && (before == Some(&f.sha256) || rel.starts_with("runtime/CSV/"))) {
                continue;
            }
            items.push(Item { rel, new: Some(f.rel.clone()), had: here.is_some(), runs: f.runs });
        }
        for f in &old.files {
            let gone = new.find(&f.rel).is_none() && f.rel != program && package::is_safe(&f.rel);
            // a file changed on this computer stays, also when the program does not need it any more
            if gone && now(&f.rel).as_ref() == Some(&f.sha256) {
                items.push(Item { rel: f.rel.clone(), new: None, had: true, runs: false });
            }
        }
        items.push(Item { rel: package::LIST.into(), new: Some(package::LIST.into()), had: self.root.join(package::LIST).exists(), runs: false });
        Ok(items)
    }

    fn swap(&self, i: &Item, staged: &Path) -> std::io::Result<()> {
        let (target, fresh) = (self.root.join(&i.rel), beside(&self.root.join(&i.rel), ".crb-new"));
        if let Some(new) = &i.new {
            std::fs::create_dir_all(target.parent().unwrap_or(&self.root))?;
            std::fs::copy(staged.join(new), &fresh)?;
            let file = std::fs::OpenOptions::new().write(true).open(&fresh)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(if i.runs { 0o755 } else { 0o644 }))?;
            }
            file.sync_all()?;
        }
        if i.had {
            move_file(&target, &self.saved(&i.rel))?;
        }
        if i.new.is_some() {
            move_file(&fresh, &target)?;
        }
        Ok(())
    }

    /// The old files come back. Can be done again after it was cut off.
    fn put_back(&self, items: &[Item]) -> std::io::Result<()> {
        let mut result = Ok(());
        for i in items.iter().rev() {
            let (target, saved) = (self.root.join(&i.rel), self.saved(&i.rel));
            let _ = std::fs::remove_file(beside(&target, ".crb-new"));
            let done = if saved.exists() {
                take_away(&target).and_then(|_| move_file(&saved, &target))
            } else if !i.had {
                take_away(&target)
            } else {
                Ok(()) // it was not moved yet
            };
            result = result.and(done);
        }
        result
    }

    fn clean(&self, j: &Journal) {
        for name in [JOURNAL, "pending.json"] {
            let _ = std::fs::remove_file(self.file(name));
        }
        let _ = std::fs::remove_dir_all(self.file("downloads"));
        if j.staged.starts_with(self.file("")) && j.staged != self.file("") {
            let _ = std::fs::remove_dir_all(&j.staged);
        }
    }

    // ---- who is at it ----

    /// The updater that is at work now.
    fn busy(&self) -> bool {
        let v = read_json(&self.file("lock.json"));
        let pid = v["pid"].as_u64().unwrap_or(0) as u32;
        pid != 0 && pid != std::process::id() && v["began"].as_f64().is_some_and(|b| sys::same(pid, b))
    }

    fn lock(&self) -> bool {
        let me = std::process::id();
        !self.busy() && write_json(&self.file("lock.json"), &json!({"pid": me, "began": sys::started(me)})).is_ok()
    }

    fn unlock(&self) {
        let _ = std::fs::remove_file(self.file("lock.json"));
    }

    // ---- in the app ----

    fn hand_over(&self, op: &str, staged: Option<&Staged>, args: &[String]) -> Result<(), String> {
        let says = |e: std::io::Error| format!("the updater could not be started: {e}");
        if self.busy() {
            return Err("another update is being installed".into());
        }
        let me = std::process::id();
        let ask = json!({"op": op, "to": staged.map(|s| &s.version), "staged": staged.map(|s| &s.dir), "from": self.version, "program": self.program,
            "args": args, "pid": me, "began": sys::started(me)});
        write_json(&self.file("pending.json"), &ask).map_err(says)?;
        // a copy does the work: the program itself is about to be replaced
        let updater = self.file(if cfg!(windows) { "updater.exe" } else { "updater" });
        let go = take_away(&updater).and_then(|_| std::fs::copy(&self.program, &updater)).and_then(|_| {
            let mut c = core3::process::hidden(&updater);
            c.arg(MARK).arg(&self.root).current_dir(&self.root);
            sys::spawn(c)
        });
        go.map(|_| ()).map_err(|e| {
            let _ = std::fs::remove_file(self.file("pending.json"));
            says(e)
        })
    }

    /// Start the updater. This program has to close now.
    pub fn install(&self, s: &Staged, args: &[String]) -> Result<(), String> {
        self.plan(&s.dir)?; // whatever is wrong with it shows before anything closes
        self.hand_over("update", Some(s), args)
    }

    pub fn undo_available(&self) -> Option<String> {
        Journal::read(&self.file("backup/info.json")).filter(|j| j.to == self.version).map(|j| j.from)
    }

    pub fn undo(&self, args: &[String]) -> Result<(), String> {
        self.undo_available().ok_or("there is no earlier version to go back to")?;
        self.hand_over("undo", None, args)
    }

    /// Before the program uses any of its files. Ends the process when the updater is at work, or when files had to be
    /// put back: then the right version is started.
    pub fn at_start(&self, args: &[String]) {
        let _ = std::fs::remove_file(beside(&self.program, ".crb-old"));
        let journal = Journal::read(&self.file(JOURNAL));
        if journal.is_none() && !self.file("pending.json").exists() {
            return;
        }
        if journal.as_ref().is_some_and(|j| std::env::var(LAUNCHED).is_ok_and(|v| v == j.goal())) {
            return; // opened by the updater, which watches this start
        }
        if self.busy() {
            self.note("An update is being installed, the program opens by itself when it is done");
            std::process::exit(0);
        }
        let Some(mut j) = journal else {
            // a request of the version before this one is not mine to judge
            let ask = read_json(&self.file("pending.json"));
            if ask.get("program").is_some() {
                self.note("The updater did not come to its work, the update was not installed");
                let _ = std::fs::remove_file(self.file("pending.json"));
            }
            return;
        };
        if j.opened && j.starts == 0 && j.to == self.version && !j.undo {
            // the updater ended before the new version was up: it gets one more start
            j.starts = 1;
            if self.save_journal(&j).is_ok() {
                return;
            }
        }
        if !self.lock() {
            return;
        }
        self.note("An update was cut off, putting the version before it back");
        let done = self.put_back(&j.items);
        if j.opened && !j.undo {
            self.mark_bad(&j.to, "its window did not open");
        }
        match done {
            Ok(()) => {
                let text = if j.undo { format!("Went back from {} to {}", j.to, j.from) } else { format!("The update to {} was cut off. Version {} was put back.", j.to, j.from) };
                self.result(&j, j.undo, &text);
                self.clean(&j);
                let _ = std::fs::remove_dir_all(self.file("backup"));
                self.unlock();
                if self.open(args, "").is_ok() {
                    std::process::exit(0);
                }
            }
            Err(e) => {
                self.result(&j, false, &format!("The version before the update could not be put back ({e}): please install it again."));
                self.clean(&j);
                self.unlock();
            }
        }
    }

    /// The window is up.
    pub fn finish_after_start(&self) {
        let _ = write_json(&self.file("health.json"), &json!({"version": self.version, "pid": std::process::id(), "at": sys::now()}));
        if self.busy() {
            return; // the updater that opened this program does the rest
        }
        if let Some(j) = Journal::read(&self.file(JOURNAL)).filter(|j| j.opened && j.to == self.version && !j.undo) {
            self.finish(&j);
        }
        // the updater of an older version keeps its own journal, and may have ended before its last step
        let old = read_json(&self.file("journal.json"));
        let owner = std::fs::read_to_string(self.file("lock")).ok().and_then(|p| p.trim().parse().ok());
        if old["to"] == json!(self.version) && old["phase"] == "started" && !owner.is_some_and(sys::alive) {
            let from = old["from"].as_str().unwrap_or_default();
            self.note(&format!("Updated from {from} to {}", self.version));
            for name in ["journal.json", "lock"] {
                let _ = std::fs::remove_file(self.file(name));
            }
            if let Some(dir) = old["staging"].as_str().map(Path::new).filter(|d| d.starts_with(self.file("")) && **d != *self.file("")) {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    // ---- in the updater ----

    fn open(&self, args: &[String], version: &str) -> std::io::Result<(u32, f64)> {
        let mut c = core3::process::hidden(&self.program);
        c.args(args).env(LAUNCHED, version).current_dir(&self.root);
        let pid = sys::spawn(c)?;
        Ok((pid, sys::started(pid).unwrap_or(0.0)))
    }

    /// Open this version and wait for its window. The error says what happened instead.
    fn try_out(&self, args: &[String], version: &str) -> Result<(), String> {
        let since = sys::now() - 2.0;
        let (pid, began) = self.open(args, version).map_err(|e| format!("it could not be started: {e}"))?;
        let up = || {
            let h = read_json(&self.file("health.json"));
            h["version"] == json!(version) && h["at"].as_f64().is_some_and(|at| at >= since)
        };
        let mut gone = false;
        let ok = sys::until(WINDOW_OPENS, || {
            gone = !sys::same(pid, began);
            up() || gone
        });
        if up() || (gone && sys::until(1.5, up)) {
            return Ok(());
        }
        if ok {
            return Err("it closed while starting".into());
        }
        sys::end(pid, true);
        sys::until(5.0, || !sys::same(pid, began));
        Err(format!("its window did not open within {WINDOW_OPENS} seconds"))
    }

    fn finish(&self, j: &Journal) {
        let _ = write_json(&self.file("backup/info.json"), &j.json());
        self.result(j, true, &format!("Updated from {} to {}", j.from, j.to));
        sys::set_listed_version(&self.root, &j.to);
        self.clean(j);
    }

    fn update(&self, ask: &Value, args: Vec<String>) {
        let word = |k: &str| ask[k].as_str().unwrap_or_default().to_string();
        let mut j = Journal { undo: false, from: self.version.clone(), to: word("to"), args, staged: word("staged").into(), opened: false, opened_at: 0.0, starts: 0, items: vec![] };
        self.note(&format!("Updating from {} to {}", j.from, j.to));
        let begin = self.plan(&j.staged).and_then(|items| {
            j.items = items;
            // one step back is kept, the newest
            stubborn(|| if self.file("backup").exists() { std::fs::remove_dir_all(self.file("backup")) } else { Ok(()) })
                .and_then(|_| self.save_journal(&j)).map_err(|e| e.to_string())
        });
        if let Err(e) = begin {
            self.result(&j, false, &format!("The update could not be installed: {e}"));
            self.clean(&j);
            let _ = self.open(&j.args, "");
            return;
        }
        let moved = j.items.iter().try_for_each(|i| self.swap(i, &j.staged).map_err(|e| format!("{} could not be replaced: {e}", i.rel)));
        let works = moved.and_then(|_| {
            (j.opened, j.opened_at) = (true, sys::now());
            self.save_journal(&j).map_err(|e| e.to_string())?;
            self.note(&format!("{} files changed, opening version {}", j.items.len(), j.to));
            self.try_out(&j.args, &j.to)
        });
        let Err(why) = works else { return self.finish(&j) };
        let (text, back) = (format!("The update to {} did not work ({why}).", j.to), self.put_back(&j.items));
        self.mark_bad(&j.to, &why);
        match back {
            Ok(()) => {
                self.result(&j, false, &format!("{text} Version {} was put back.", j.from));
                let _ = std::fs::remove_dir_all(self.file("backup"));
            }
            Err(e) => self.result(&j, false, &format!("{text} The version before it could not be put back either ({e}): please install it again.")),
        }
        self.clean(&j);
        if let Err(e) = self.open(&j.args, "") {
            self.note(&format!("Version {} could not be opened: {e}", j.from));
        }
    }

    fn go_back(&self, args: Vec<String>) {
        let Some(mut j) = Journal::read(&self.file("backup/info.json")).filter(|j| j.to == self.version) else { return };
        (j.undo, j.opened, j.args) = (true, false, args);
        self.note(&format!("Going back from {} to {}", j.to, j.from));
        let done = self.save_journal(&j).and_then(|_| self.put_back(&j.items));
        match &done {
            Ok(()) => {
                self.mark_bad(&j.to, "you went back to the version before");
                self.result(&j, true, &format!("Went back from {} to {}", j.to, j.from));
                sys::set_listed_version(&self.root, &j.from);
                let _ = std::fs::remove_dir_all(self.file("backup"));
            }
            Err(e) => self.result(&j, false, &format!("Going back to {} did not work: {e}", j.from)),
        }
        self.clean(&j);
        let _ = self.open(&j.args, "");
    }
}

impl Journal {
    /// The version that is opened at the end.
    fn goal(&self) -> &str {
        if self.undo { &self.from } else { &self.to }
    }
}

/// The work of the updater process.
pub fn updater(root: &Path) -> i32 {
    let mut p = Place { root: root.into(), version: String::new(), program: PathBuf::new() };
    let ask = read_json(&p.file("pending.json"));
    let (Some(version), Some(program)) = (ask["from"].as_str(), ask["program"].as_str()) else { return 1 };
    (p.version, p.program) = (version.into(), program.into());
    if !p.lock() {
        return 2;
    }
    let (pid, began) = (ask["pid"].as_u64().unwrap_or(0) as u32, ask["began"].as_f64().unwrap_or(0.0));
    if pid != 0 && !sys::until(APP_CLOSES, || !sys::same(pid, began)) {
        p.note("The program did not close, the update was not installed");
        let _ = std::fs::remove_file(p.file("pending.json"));
        p.unlock();
        return 3;
    }
    let args = ask["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect();
    if ask["op"] == "undo" { p.go_back(args) } else { p.update(&ask, args) }
    p.unlock();
    0
}
