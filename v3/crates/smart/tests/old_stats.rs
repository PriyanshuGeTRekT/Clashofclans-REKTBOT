//! The reader for the older version's database on its own: it must never panic and never use a half-written file.
#[path = "../src/old_stats.rs"]
mod old_stats;
use old_stats::{tables, Cell};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/old-stats.db");

#[test]
fn reads_all_rows_in_order() {
    let [settings, queue] = tables(FILE.as_ref(), ["settings", "queue"]).unwrap();
    assert_eq!((settings.len(), queue.len()), (1, 40));
    assert_eq!(settings[0][0].text(), Some("identity"));
    assert!((0..40).all(|i| queue[i][1] == Cell::Int(1_799_990_000 + i as i64)));
    assert!(tables(FILE.as_ref(), ["settings", "nothing"]).is_none());
}

#[test]
fn refuses_what_was_cut_off_and_survives_damage() {
    let dir = std::env::temp_dir().join(format!("old-stats-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("s.db");
    let good = std::fs::read(FILE).unwrap();
    std::fs::write(&copy, &good).unwrap();
    for end in ["-journal", "-wal"] {
        let beside = dir.join(format!("s.db{end}"));
        std::fs::write(&beside, "").unwrap();
        assert!(tables(&copy, ["queue"]).is_some(), "an empty {end} is a finished one");
        std::fs::write(&beside, "x").unwrap();
        assert!(tables(&copy, ["queue"]).is_none());
        std::fs::remove_file(beside).unwrap();
    }
    for n in (0..good.len()).step_by(701) {
        std::fs::write(&copy, &good[..n]).unwrap();
        assert!(tables(&copy, ["settings", "queue"]).is_none(), "{n} bytes");
    }
    let mut r = fastrand::Rng::with_seed(7);
    for _ in 0..400 {
        let mut bad = good.clone();
        for _ in 0..20 {
            let at = r.usize(16..bad.len());
            bad[at] = r.u8(..);
        }
        std::fs::write(&copy, &bad).unwrap();
        let _ = tables(&copy, ["settings", "queue"]);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
