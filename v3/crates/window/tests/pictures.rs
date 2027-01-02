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

/// What opens on a page: the live picture, the log, the first start, a question.
#[test]
fn parts() {
    for (name, size) in [("wide", (1180, 760)), ("narrow", (700, 760)), ("low", (1000, 520)), ("least", (560, 480)), ("huge", (2200, 1300))] {
        let t = open(&Look { phase: "running", accounts: true, size, ..Default::default() });
        t.save(&format!("part-{name}-home"));
        t.act("live", "");
        t.wait(1100);
        t.save(&format!("part-{name}-live"));
        t.act("go", "activity");
        t.act("tab", "log");
        t.settle();
        t.save(&format!("part-{name}-log"));
        t.act("go", "settings");
        t.save(&format!("part-{name}-settings"));
        t.act("go", "accounts");
        t.act("forget", "");
        t.settle();
        t.save(&format!("part-{name}-question"));
    }
    for (i, theme) in ["dark", "light", "contrast"].iter().enumerate() {
        let t = open(&Look { theme, welcome: true, size: [(1180, 760), (760, 700), (1180, 760)][i], ..Default::default() });
        for step in 0..3 {
            t.save(&format!("part-welcome-{theme}-{step}"));
            t.act("step", "1");
            t.settle();
        }
    }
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

#[test]
fn report() {
    for (name, l) in [("dark", Look::default()), ("light", Look { theme: "light", size: (1180, 1300), ..Default::default() }), ("contrast", Look { theme: "contrast", size: (1180, 1300), ..Default::default() }),
        ("narrow", Look { size: (620, 1300), ..Default::default() }), ("least", Look { size: (560, 480), ..Default::default() }), ("large", Look { scale: 1.5, size: (1180, 900), ..Default::default() }), ("ar", Look { lang: "ar", size: (1180, 1300), ..Default::default() })] {
        let t = open(&l);
        t.act("report", "");
        t.act("report-shot", "2");
        t.write("It stops");
        t.save(&format!("report-{name}"));
    }
}
