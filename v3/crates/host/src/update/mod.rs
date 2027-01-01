//! Updates from our website, with GitHub as the witness: as long as it answers, its version and checksum count, so that
//! nobody who gets into the website can hand out a changed program. The app downloads a package, checks and unpacks it into `.crb/updates`, starts
//! a copy of itself as the updater and closes. The updater swaps the files, opens the new version and waits until its
//! window is up; when that does not happen, the old version comes back and opens instead.
//!
//! Settings, logs, attack scripts the user changed and everything else outside `package::in_scope` are never touched.
pub(crate) mod net;
pub mod package;
mod swap;

use crate::{farm, state, sys};
use core3::{paths, say};
pub use package::platform;
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
pub use swap::Outcome;

const CANCELLED: &str = "cancelled";
const REPO: &str = "PriyanshuGeTRekT/Clashofclans-REKTBOT";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    Stable,
    /// also releases marked as a preview
    Preview,
}

/// How a release gets onto this computer.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// `download`, then `install_and_restart`
    Here(Package),
    /// only by hand from its page, and why
    ByHand(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// A release that is newer than this program.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub way: Way,
    /// the user skipped it, or it did not start here before: don't offer it without being asked
    pub quiet: bool,
}

/// A checked package, unpacked and ready to be installed.
#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub version: String,
    dir: PathBuf,
}

/// Where a copy of the program is installed.
#[derive(Clone, Debug)]
pub struct Place {
    /// the folder that has `runtime` in it
    pub root: PathBuf,
    pub version: String,
    pub program: PathBuf,
}

/// The numbers of a version; one with a word behind them (3.0.0-beta) comes before the one without.
fn order(version: &str) -> ([u64; 4], bool, Vec<(u64, String)>) {
    let v = version.trim().trim_start_matches(['v', 'V']);
    let v = v.split('+').next().unwrap_or("");
    let (core, word) = v.split_once('-').unwrap_or((v, ""));
    let mut n = [0; 4];
    for (n, part) in n.iter_mut().zip(core.split('.')) {
        *n = part.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
    }
    (n, word.is_empty(), word.split('.').map(|w| (w.parse().unwrap_or(0), w.into())).collect())
}

pub fn is_newer(a: &str, b: &str) -> bool {
    order(a) > order(b)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_string()
}

fn read_json(path: &Path) -> Value {
    std::fs::read(path).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
}

fn write_json(path: &Path, v: &Value) -> std::io::Result<()> {
    paths::write_whole(path, serde_json::to_string_pretty(v)?.as_bytes())
}

/// Is this a latest.json?
fn sound(v: &Value) -> bool {
    v["schema"] == 1 && !text(&v["version"]).is_empty()
}

/// Package data from outside: without a sound checksum there is no package.
fn package_of(v: &Value) -> Option<Package> {
    let sha256 = text(&v["sha256"]).to_lowercase();
    let (name, url) = (text(&v["name"]), text(&v["url"]));
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c)) && !name.starts_with('.');
    (plain && !url.is_empty() && sha256.len() == 64 && sha256.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| Package { name, url, size: v["size"].as_u64().unwrap_or(0), sha256 })
}

impl Place {
    /// The running program.
    pub fn here() -> Place {
        let app = paths::app("");
        let app = app.canonicalize().map(plain_path).unwrap_or(app);
        let program = std::env::current_exe().and_then(|p| p.canonicalize()).map(plain_path).unwrap_or_default();
        Place { root: app.parent().map(Path::to_path_buf).unwrap_or_default(), version: env!("CARGO_PKG_VERSION").into(), program }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join(".crb/updates").join(name)
    }

    fn note(&self, text: &str) {
        say!("[UPDATE] {text}");
        let line = format!("{} {text}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        let _ = std::fs::create_dir_all(self.file("")).and_then(|_| {
            std::fs::OpenOptions::new().create(true).append(true).open(self.file("updater.log"))?.write_all(line.as_bytes())
        });
    }

    /// The newest release, when it is newer than this program.
    pub fn check(&self, channel: Channel) -> Result<Option<Release>, String> {
        let net = net::Net::new(&self.version);
        let latest = std::env::var("CRB_UPDATE_URL").unwrap_or_else(|_| format!("https://github.com/{REPO}/releases/latest/download/latest.json"));
        let far = || match channel {
            // a release without this file, or with a broken one: ask the API
            Channel::Stable => match net.json(&latest)? {
                Some(v) if sound(&v) => Ok(Some(v)),
                _ => self.from_api(&net, channel),
            },
            Channel::Preview => self.from_api(&net, channel),
        };
        let site = core3::site::address();
        let near = || {
            let name = if channel == Channel::Stable { "stable" } else { "preview" };
            net.json(&format!("{}/updates/{name}", site.as_ref()?)).ok().flatten().filter(sound)
        };
        let info = match far() {
            Ok(Some(v)) => Some(v),
            other => match near() {
                Some(v) => Some(v),
                None => other?,
            },
        };
        let Some(info) = info else { return Err("no release has been published yet".into()) };
        let version = text(&info["version"]).trim_start_matches(['v', 'V']).to_string();
        if order(&version).0 == [0; 4] {
            return Err("the release has no version number".into());
        }
        if !is_newer(&version, &self.version) {
            return Ok(None);
        }
        let (package, least) = (package_of(&info["packages"][platform()]), text(&info["min_version"]));
        let inside = self.program.starts_with(&self.root);
        let way = match package {
            _ if self.root.join(".git").exists() || !inside => Way::ByHand("this copy is a folder of its source code".into()),
            _ if !least.is_empty() && is_newer(&least, &self.version) => Way::ByHand("this step is too big, it needs the installer".into()),
            Some(p) => Way::Here(p),
            None => Way::ByHand("it has no package for this system".into()),
        };
        let quiet = text(&state::part("updates").get("skip").cloned().unwrap_or_default()) == version
            || read_json(&self.file("bad_versions.json")).get(&version).is_some();
        let page = match site {
            Some(s) => format!("{s}/download"),
            None => Some(text(&info["page"])).filter(|p| p.starts_with("https://github.com/")).unwrap_or_else(|| format!("https://github.com/{REPO}/releases")),
        };
        Ok(Some(Release { version, notes: text(&info["notes"]), page, way, quiet }))
    }

    /// The same facts as latest.json has, from GitHub's own list of releases.
    fn from_api(&self, net: &net::Net, channel: Channel) -> Result<Option<Value>, String> {
        let base = std::env::var("CRB_UPDATE_API").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases"));
        let answer = net.json(&if channel == Channel::Stable { format!("{base}/latest") } else { format!("{base}?per_page=20") })?;
        let all = match answer {
            Some(Value::Array(a)) => a,
            Some(v) => vec![v],
            None => return Ok(None),
        };
        let newest = all.into_iter().filter(|r| r["draft"] != true && r["tag_name"].is_string()).max_by_key(|r| order(&text(&r["tag_name"])));
        let Some(r) = newest else { return Ok(None) };
        let version = text(&r["tag_name"]).trim_start_matches(['v', 'V']).to_string();
        let asset = |name: &str| r["assets"].as_array().into_iter().flatten().find(|a| a["name"] == name);
        if let Some(v) = asset("latest.json").and_then(|a| net.json(&text(&a["browser_download_url"])).ok().flatten()) {
            if v["schema"] == 1 && text(&v["version"]) == version {
                return Ok(Some(v));
            }
        }
        let mut packages = Map::new();
        if let Some(a) = asset(&package::file_name(&version, platform())) {
            let sha = text(&a["digest"]);
            packages.insert(platform().into(), json!({"name": a["name"], "url": a["browser_download_url"], "size": a["size"],
                "sha256": sha.strip_prefix("sha256:").unwrap_or_default()}));
        }
        Ok(Some(json!({"version": version, "notes": r["body"], "page": r["html_url"], "packages": packages})))
    }

    /// Download the package, check it and unpack it. `progress` gets the bytes so far and in all, and says whether to
    /// go on.
    pub fn download(&self, r: &Release, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<Staged, String> {
        let p = match &r.way {
            Way::Here(p) => p,
            Way::ByHand(why) => return Err(why.clone()),
        };
        let says = |what: &str, e: std::io::Error| format!("{what}: {e}");
        if p.size > package::MOST_BYTES {
            return Err("the update is unexpectedly big: not downloading it".into());
        }
        let zip = self.file("downloads").join(&p.name);
        std::fs::create_dir_all(self.file("downloads")).map_err(|e| says("no room for the update", e))?;
        if package::sha256_file(&zip).ok().as_ref() != Some(&p.sha256) {
            let part = zip.with_extension("part");
            // from the website when there is one, else from where the facts point to
            let near = core3::site::address().map(|s| self.fetch(p, &format!("{s}/files/{}/{}", r.version, p.name), &part, progress));
            let done = match near {
                Some(Ok(())) => Ok(()),
                Some(Err(e)) if e == CANCELLED => Err(e),
                other => {
                    if let Some(Err(e)) = other {
                        self.note(&format!("the website did not have the update ({e}): trying {}", p.url.split('/').nth(2).unwrap_or_default()));
                    }
                    self.fetch(p, &p.url, &part, progress)
                }
            };
            if let Err(e) = done.and_then(|_| std::fs::rename(&part, &zip).map_err(|e| says("the download could not be saved", e))) {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
        }
        let dir = self.file(&format!("staging-{}", r.version));
        let _ = std::fs::remove_dir_all(&dir);
        package::unpack(&zip, &dir, &r.version).map_err(|e| {
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_file(&zip);
            format!("the update package is not usable: {e}")
        })?;
        Ok(Staged { version: r.version.clone(), dir })
    }

    fn fetch(&self, p: &Package, url: &str, to: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), String> {
        let mut body = net::Net::new(&self.version).open(url)?;
        let mut file = std::fs::File::create(to).map_err(|e| format!("the download could not be saved: {e}"))?;
        let (mut hash, mut done, mut buf) = (package::Hash::new(), 0u64, vec![0; 256 * 1024]);
        loop {
            if !progress(done, p.size) {
                return Err(CANCELLED.into());
            }
            let n = body.read(&mut buf).map_err(|e| format!("the download stopped: {e}"))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > package::MOST_BYTES || (p.size > 0 && done > p.size) {
                return Err("the update is bigger than announced: stopped".into());
            }
            hash.add(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|e| format!("the download could not be saved: {e}"))?;
        }
        file.sync_all().map_err(|e| format!("the download could not be saved: {e}"))?;
        if p.size > 0 && done != p.size {
            return Err("the download is incomplete: try again".into());
        }
        if hash.text() != p.sha256 {
            return Err("the download is damaged (its checksum does not match): try again".into());
        }
        Ok(())
    }
}

/// Windows writes whole paths as \\?\C:\..., which other programs do not understand.
fn plain_path(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")).filter(|s| !s.starts_with("UNC")) {
        Some(s) => s.into(),
        None => p,
    }
}

// ---- for the app ----

/// Must be the first line of `main`: this process can be the updater, and an update that was cut off has to be put
/// right before anything of the program is used. Does not return in those cases.
pub fn at_start() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mark, root] = &args[..] {
        if mark == swap::MARK {
            std::process::exit(swap::updater(Path::new(root)));
        }
    }
    if !farm::is_extra() {
        Place::here().at_start(&args);
    }
}

/// The newest release when it is newer than this program. None for an extra bot: the main one looks after updates.
pub fn check(channel: Channel) -> Result<Option<Release>, String> {
    if farm::is_extra() {
        return Ok(None);
    }
    let _ = state::change("updates", [("last_check".to_string(), json!(sys::now()))]);
    Place::here().check(channel)
}

pub fn download(r: &Release, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<Staged, String> {
    Place::here().download(r, progress)
}

/// Close this program, install the update and open the new version with these arguments. Stop the bot and close the
/// extra bots first. Comes back only when the updater could not be started, with the reason.
pub fn install_and_restart(s: Staged, args: &[String]) -> String {
    match Place::here().install(&s, args) {
        Ok(()) => std::process::exit(0),
        Err(e) => e,
    }
}

/// Call once the window is up: the updater waits for it, and puts the old version back when it does not come.
pub fn finish_after_start() {
    if !farm::is_extra() {
        Place::here().finish_after_start();
    }
}

/// How the last update went, told once.
pub fn last_result() -> Option<Outcome> {
    Place::here().last_result()
}

/// The version `undo` goes back to.
pub fn undo_available() -> Option<String> {
    Place::here().undo_available()
}

/// Close this program and bring the version before the last update back. Comes back only when that did not work.
pub fn undo(args: &[String]) -> String {
    match Place::here().undo(args) {
        Ok(()) => std::process::exit(0),
        Err(e) => e,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// look for updates by itself
    pub check: bool,
    /// install them by itself
    pub auto: bool,
    /// a version the user does not want
    pub skip: String,
    /// seconds since 1970
    pub last_check: f64,
}

pub fn prefs() -> Prefs {
    let p = state::part("updates");
    let get = |k: &str| p.get(k).cloned().unwrap_or_default();
    Prefs { check: get("check") != false, auto: get("auto") == true, skip: text(&get("skip")), last_check: get("last_check").as_f64().unwrap_or(0.0) }
}

pub fn save_prefs(p: &Prefs) -> std::io::Result<()> {
    let new = [("check", json!(p.check)), ("auto", json!(p.auto)), ("skip", json!(p.skip)), ("last_check", json!(p.last_check))];
    state::change("updates", new.map(|(k, v)| (k.to_string(), v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_in_order() {
        for (new, old) in [("3.0.1", "3.0.0"), ("v3.10.0", "3.9.9"), ("3.0.0", "3.0.0-beta.2"), ("3.0.0-beta.10", "3.0.0-beta.9"), ("3.1", "3.0.9"), ("3.0.0-dev", "2.1.9")] {
            assert!(is_newer(new, old) && !is_newer(old, new), "{new} {old}");
        }
        assert!(!is_newer("3.0", "3.0.0") && !is_newer("v3.0.0", "3.0.0"));
    }

    #[test]
    fn a_package_needs_a_checksum_and_a_plain_name() {
        let good = json!({"name": "a-3.0.0.zip", "url": "https://github.com/x", "size": 5, "sha256": "AB".repeat(32)});
        assert_eq!(package_of(&good).unwrap().sha256, "ab".repeat(32));
        for (key, bad) in [("name", "../a.zip"), ("name", ""), ("name", "..\\a"), ("sha256", "12"), ("url", "")] {
            let mut v = good.clone();
            v[key] = json!(bad);
            assert!(package_of(&v).is_none(), "{key} {bad}");
        }
    }
}
