//! An update package: a zip with the files of the program and `app_manifest.json`, the list of them with checksums.
//! The same list lies in the folder of an installed program and says what belongs to it.
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const LIST: &str = "app_manifest.json";
pub const MOST_BYTES: u64 = 400 * 1024 * 1024;
const MOST_FILES: usize = 20_000;

/// What an update replaces, besides the program. Everything else in the folder belongs to the user.
const DIRS: &[&str] = &["runtime/templates/", "runtime/assets/", "runtime/CSV/", "runtime/Tools/", "launcher/"];
/// Old shortcuts on the desktop start `run_bot.py`: a package without it would take it away.
const FILES: &[&str] = &["VERSION", "README.md", "LICENSE.txt", "runtime/run_bot.py", "runtime/community-stats.json", "Start Clash Rekt Bot.bat", "Start Clash Rekt Bot.command", "start-clash-rekt-bot.sh"];

/// The name of this system in latest.json and in the names of packages.
pub fn platform() -> &'static str {
    const NAME: &str = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
    const ARM: bool = cfg!(target_arch = "aarch64");
    match (NAME, ARM) {
        ("windows", false) => "windows-x86_64",
        ("windows", true) => "windows-aarch64",
        ("macos", false) => "macos-x86_64",
        ("macos", true) => "macos-aarch64",
        (_, false) => "linux-x86_64",
        _ => "linux-aarch64",
    }
}

pub fn file_name(version: &str, platform: &str) -> String {
    format!("ClashRektBot-{version}-{platform}.zip")
}

/// A clean path below the folder of the program: no way up, no drive, not absolute.
pub fn is_safe(rel: &str) -> bool {
    !rel.is_empty() && rel.len() <= 400 && !rel.contains(['\\', ':', '\0']) && rel.split('/').all(|p| !p.is_empty() && !p.ends_with(['.', ' ']) && p != "..")
}

pub fn in_scope(rel: &str) -> bool {
    FILES.contains(&rel) || DIRS.iter().any(|d| rel.starts_with(d))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub rel: String,
    pub sha256: String,
    pub size: u64,
    /// a program, for macOS and Linux
    pub runs: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub version: String,
    pub platform: String,
    /// which of the files is the program itself; it goes to wherever the installed one is
    pub program: String,
    pub files: Vec<Entry>,
}

impl List {
    pub fn read(bytes: &[u8]) -> Option<List> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let word = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let files = v["files"].as_object()?.iter().map(|(rel, f)| Some(Entry {
            rel: rel.clone(), sha256: f["sha256"].as_str()?.to_lowercase(), size: f["size"].as_u64().unwrap_or(0), runs: f["x"] == true,
        })).collect::<Option<_>>()?;
        Some(List { version: word("version"), platform: word("platform"), program: word("program"), files })
    }

    pub fn of(folder: &Path) -> Option<List> {
        List::read(&std::fs::read(folder.join(LIST)).ok()?)
    }

    fn text(&self) -> String {
        let files: Map<String, Value> = self.files.iter().map(|f| {
            let mut e = json!({"sha256": f.sha256, "size": f.size});
            if f.runs {
                e["x"] = json!(true);
            }
            (f.rel.clone(), e)
        }).collect();
        let all = json!({"schema": 1, "name": "Clash Rekt Bot", "version": self.version, "platform": self.platform, "program": self.program, "files": files});
        serde_json::to_string_pretty(&all).unwrap_or_default()
    }

    pub fn find(&self, rel: &str) -> Option<&Entry> {
        self.files.iter().find(|f| f.rel == rel)
    }

    /// Is this list what an update for this computer has to look like?
    fn sound(&self, version: &str) -> Result<(), String> {
        if self.version != version {
            return Err(format!("it is version {}, not {version}", self.version));
        }
        if self.platform != platform() {
            return Err(format!("it is for {}", self.platform));
        }
        if self.find(&self.program).is_none() {
            return Err("the program is missing".into());
        }
        match self.files.iter().find(|f| !is_safe(&f.rel) || !(in_scope(&f.rel) || f.rel == self.program)) {
            Some(f) => Err(format!("it has a file outside the program: {:?}", f.rel)),
            None => Ok(()),
        }
    }

    /// Every file is there with the right content.
    pub fn verify(&self, folder: &Path) -> Result<(), String> {
        self.sound(&self.version)?;
        match self.files.iter().find(|f| sha256_file(&folder.join(&f.rel)).ok().as_ref() != Some(&f.sha256)) {
            Some(f) => Err(format!("the update is damaged ({})", f.rel)),
            None => Ok(()),
        }
    }
}

pub struct Hash(Sha256);

impl Hash {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Hash {
        Hash(Sha256::new())
    }

    pub fn add(&mut self, d: &[u8]) {
        self.0.update(d);
    }

    pub fn text(self) -> String {
        self.0.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Copy to the end, at most `most` bytes, and give the checksum.
fn copy(from: &mut impl Read, to: &mut impl Write, most: u64) -> std::io::Result<String> {
    let (mut hash, mut buf, mut left) = (Hash::new(), vec![0; 256 * 1024], most);
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(hash.text());
        }
        left = left.checked_sub(n as u64).ok_or_else(|| std::io::Error::other("bigger than its list says"))?;
        hash.add(&buf[..n]);
        to.write_all(&buf[..n])?;
    }
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    copy(&mut std::fs::File::open(path)?, &mut std::io::sink(), u64::MAX)
}

/// Check a package from top to bottom while unpacking it into an empty folder.
pub fn unpack(zip: &Path, to: &Path, version: &str) -> Result<List, String> {
    let bad = |e: &dyn std::fmt::Display| e.to_string();
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
    let mut text = vec![];
    z.by_name(LIST).map_err(|_| "it has no list of files")?.take(MOST_BYTES / 10).read_to_end(&mut text).map_err(|e| bad(&e))?;
    let list = List::read(&text).ok_or("its list of files can't be read")?;
    list.sound(version)?;
    if list.files.len() > MOST_FILES || list.files.iter().try_fold(0u64, |n, f| n.checked_add(f.size)).is_none_or(|n| n > MOST_BYTES) {
        return Err("it is too big".into());
    }
    let mut seen = 0;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| bad(&e))?;
        let name = f.name().map_err(|e| bad(&e))?.to_string();
        if f.is_dir() || name == LIST {
            continue;
        }
        let e = list.find(&name).ok_or_else(|| format!("{name:?} is not in its list"))?;
        let target = to.join(&name);
        std::fs::create_dir_all(target.parent().unwrap_or(to)).map_err(|e| bad(&e))?;
        let mut out = std::fs::File::create_new(&target).map_err(|e| format!("{name}: {e}"))?;
        if copy(&mut f, &mut out, e.size).map_err(|e| format!("{name}: {e}"))? != e.sha256 {
            return Err(format!("{name} is damaged"));
        }
        seen += 1;
    }
    if seen != list.files.len() {
        return Err("files of its list are missing".into());
    }
    std::fs::write(to.join(LIST), text).map_err(|e| bad(&e))?;
    Ok(list)
}

fn walk(folder: &Path, rel: &str, out: &mut Vec<String>) {
    let mut all: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
    all.sort_by_key(|e| e.file_name());
    for e in all {
        let name = e.file_name().to_string_lossy().into_owned();
        let part = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if e.path().is_dir() {
            if !matches!(name.as_str(), "__pycache__" | ".git" | ".crb") {
                walk(&e.path(), &part, out);
            }
        } else if in_scope(&part) && is_safe(&part) && !matches!(name.as_str(), ".DS_Store" | "Thumbs.db" | "desktop.ini") && !name.ends_with(".crb-new") {
            out.push(part);
        }
    }
}

/// Make the package of a finished program folder. `program` is the path of the program in it, and `runs` lists the
/// other files that are programs. The list of files is also written into the folder: an installer has to bring it along.
pub fn pack(folder: &Path, program: &str, runs: &[&str], version: &str, platform: &str, to: &Path) -> Result<PathBuf, String> {
    let mut names = vec![];
    walk(folder, "", &mut names);
    if !names.iter().any(|n| n == program) {
        names.push(program.into());
    }
    let mut list = List { version: version.into(), platform: platform.into(), program: program.into(), files: vec![] };
    for rel in names {
        let path = folder.join(&rel);
        let size = path.metadata().map_err(|e| format!("{rel}: {e}"))?.len();
        let runs = rel == program || runs.contains(&rel.as_str()) || rel.ends_with(".sh") || rel.ends_with(".command");
        list.files.push(Entry { sha256: sha256_file(&path).map_err(|e| format!("{rel}: {e}"))?, rel, size, runs });
    }
    let text = list.text();
    std::fs::write(folder.join(LIST), &text).map_err(|e| e.to_string())?;
    let zip = to.join(file_name(version, platform));
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip)?);
        let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file(LIST, how)?;
        z.write_all(text.as_bytes())?;
        for f in &list.files {
            z.start_file(&*f.rel, how.unix_permissions(if f.runs { 0o755 } else { 0o644 }))?;
            std::io::copy(&mut std::fs::File::open(folder.join(&f.rel))?, &mut z)?;
        }
        z.finish()?.sync_all()?;
        Ok(())
    };
    write().map_err(|e| e.to_string())?;
    Ok(zip)
}

/// The entry of a package in the "packages" part of latest.json.
pub fn entry(zip: &Path, url: &str) -> std::io::Result<Value> {
    let name = zip.file_name().unwrap_or_default().to_string_lossy();
    Ok(json!({"name": name, "url": url, "size": zip.metadata()?.len(), "sha256": sha256_file(zip)?}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_stay_inside() {
        assert!(is_safe("runtime/templates/a b.png") && in_scope("runtime/CSV/Attack/x.csv") && in_scope("VERSION"));
        for bad in ["", "/etc/x", "runtime/../x", "runtime//x", "c:/x", "a\\b", "runtime/templates/..", "runtime/x./y", "."] {
            assert!(!is_safe(bad), "{bad}");
        }
        for not in ["runtime/profiles/config.json", "runtime/bot.config", "runtime/logs/x", "runtime/instances/a/x", ".crb/x", "source/main.py"] {
            assert!(!in_scope(not), "{not}");
        }
    }
}
