//! Reading words with Tesseract, when it is installed next to the bot or on the PC.
use crate::{paths, process, say};
use imgproc::{scale, Img, Interp};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub conf: f32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// block, paragraph and line: equal for words that stand on one line
    pub line: (u32, u32, u32),
}

/// Tesseract, when it is there and can read English. On some Linux systems the language is a package of its own.
pub fn program() -> Option<PathBuf> {
    static SEEN: Mutex<Option<(PathBuf, bool, Instant)>> = Mutex::new(None);
    let exe = installed()?;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let known = seen.as_ref().filter(|(p, good, at)| *p == exe && (*good || at.elapsed().as_secs() < 60)).map(|s| s.1);
    let good = known.unwrap_or_else(|| {
        let mut c = command(&exe);
        c.arg("--list-langs");
        let good = process::output(c, None, 20.0).is_none_or(|(_, out)| out.is_empty() || speaks_english(&String::from_utf8_lossy(&out)));
        if !good && seen.is_none() {
            say!("[LOG] Tesseract has no English language data, so numbers and names can't be read. \
                  Install it: tesseract-data-eng (Arch), tesseract-ocr-eng (Debian, Ubuntu), tesseract-langpack-eng (Fedora)");
        }
        *seen = Some((exe.clone(), good, Instant::now()));
        good
    });
    good.then_some(exe)
}

/// Is English on the list of `tesseract --list-langs`? A line may hold a folder: "script/Latin".
fn speaks_english(list: &str) -> bool {
    list.lines().any(|l| l.trim() == "eng")
}

fn command(exe: &Path) -> Command {
    let mut c = process::hidden(exe);
    let data = exe.with_file_name("tessdata");
    if data.is_dir() {
        c.env("TESSDATA_PREFIX", data);
    }
    c
}

fn installed() -> Option<PathBuf> {
    let name = if cfg!(windows) { "tesseract.exe" } else { "tesseract" };
    let mut places = vec![paths::app("Tools/tesseract").join(name)];
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)"] {
            places.extend(std::env::var_os(base).map(|p| PathBuf::from(p).join("Tesseract-OCR").join(name)));
        }
    } else {
        places.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(|p| PathBuf::from(p).join(name)));
    }
    places.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths).map(|p| p.join(name)));
    places.into_iter().find(|p| p.is_file())
}

fn run(img: &Img, psm: u32, extra: &[&str], tail: &[&str]) -> Option<String> {
    let exe = program()?;
    let mut c = command(&exe);
    // one thread each: Tesseract gets slower, not faster, when several looks run at once
    c.env("OMP_THREAD_LIMIT", "1").args(["stdin", "stdout", "--psm", &psm.to_string()]).args(extra).args(tail);
    let (ok, out) = process::output(c, Some(&img.png()), 20.0)?;
    ok.then(|| String::from_utf8_lossy(&out).into_owned())
}

/// The text of a picture, line breaks kept. Empty when nothing was read or Tesseract is missing.
pub fn text(img: &Img, psm: u32, extra: &[&str]) -> String {
    run(img, psm, extra, &[]).unwrap_or_default().trim().to_string()
}

/// Every word with its place in the picture.
pub fn data(img: &Img, psm: u32) -> Vec<Word> {
    let table = run(img, psm, &[], &["tsv"]).unwrap_or_default();
    table.lines().skip(1).filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| c.get(i)?.parse::<f32>().ok();
        let word = c.get(11)?.trim();
        (!word.is_empty()).then_some(Word {
            text: word.into(), conf: n(10)?, x: n(6)? as i32, y: n(7)? as i32, w: n(8)? as i32, h: n(9)? as i32,
            line: (n(2)? as u32, n(3)? as u32, n(4)? as u32),
        })
    }).collect()
}

/// Lower-case words of at least three letters or digits, read twice as large, places in the picture given.
pub fn words(img: &Img) -> Vec<Word> {
    let big = scale(img, 2.0, 2.0, Interp::Cubic);
    [11, 6].iter().flat_map(|&psm| data(&big, psm)).filter_map(|w| {
        let text: String = w.text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
        (text.chars().count() >= 3).then(|| Word { text, x: w.x / 2, y: w.y / 2, w: w.w / 2, h: w.h / 2, ..w })
    }).collect()
}

/// How alike two texts are, 0 to 1 (Python's difflib.SequenceMatcher.ratio).
pub fn alike(a: &str, b: &str) -> f64 {
    fn blocks(a: &[char], b: &[char]) -> usize {
        let (mut best, mut ai, mut bi) = (0, 0, 0);
        let mut run = vec![0usize; b.len() + 1];
        for i in 0..a.len() {
            let mut next = vec![0usize; b.len() + 1];
            for j in 0..b.len() {
                if a[i] == b[j] {
                    next[j + 1] = run[j] + 1;
                    if next[j + 1] > best {
                        (best, ai, bi) = (next[j + 1], i + 1 - next[j + 1], j + 1 - next[j + 1]);
                    }
                }
            }
            run = next;
        }
        if best == 0 { 0 } else { best + blocks(&a[..ai], &b[..bi]) + blocks(&a[ai + best..], &b[bi + best..]) }
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() { 1.0 } else { 2.0 * blocks(&a, &b) as f64 / (a.len() + b.len()) as f64 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn english_has_to_be_on_the_list() {
        assert!(super::speaks_english("List of available languages in \"/usr/share/tessdata/\" (2):\r\neng\r\nosd\r\n"));
        assert!(!super::speaks_english("List of available languages in \"/usr/share/eng/\" (1):\nosd\n") && !super::speaks_english(""));
    }
}
