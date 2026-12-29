//! Draws every page in every look. CRB_PICTURES=<folder> keeps the pictures.
mod common;
use common::{open, Look};

fn pages(l: &Look, name: &str) {
    let t = open(l);
    for (i, page) in ["home", "jobs", "accounts", "activity", "settings"].iter().enumerate() {
        t.ctrl(&(i + 1).to_string());
        t.save(&format!("{name}-{page}"));
    }
}

#[test]
fn looks() {
    pages(&Look::default(), "dark");
    pages(&Look { theme: "light", phase: "running", advanced: true, accounts: true, ..Default::default() }, "light");
    pages(&Look { theme: "contrast", phase: "problem", ..Default::default() }, "contrast");
    pages(&Look { theme: "light", size: (700, 640), phase: "running", ..Default::default() }, "small");
    pages(&Look { theme: "light", phase: "running", advanced: true, accounts: true, size: (1180, 2600), ..Default::default() }, "tall");
    pages(&Look { theme: "dark", scale: 1.5, size: (1180, 800), phase: "running", ..Default::default() }, "large");
}

#[test]
fn languages() {
    for lang in ["ar", "fa", "de", "hi", "ja", "ko", "ru", "th", "tw", "vi", "zh"] {
        pages(&Look { lang, phase: "running", accounts: true, ..Default::default() }, lang);
    }
}

/// The pictures of the README.
#[test]
fn guide() {
    let l = Look { phase: "running", accounts: true, size: (1860, 1200), guide: true, ..Default::default() };
    pages(&l, "guide");
    pages(&Look { theme: "light", ..l }, "guide-light");
}
