//! Compares every function with what OpenCV gave (tools/opencv_vectors.py writes the files; without them this passes).
use imgproc::*;
use serde_json::Value;
use std::collections::BTreeMap;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors")
}

fn raw(v: &Value) -> (Vec<u8>, usize, usize, usize) {
    let n = |k: &str| v[k].as_u64().unwrap() as usize;
    (std::fs::read(dir().join(v["f"].as_str().unwrap())).unwrap(), n("w"), n("h"), n("c"))
}

fn img(v: &Value) -> Img {
    let (d, w, h, c) = raw(v);
    Img { w, h, c, d }
}

fn map(v: &Value) -> Map {
    let (d, w, h, _) = raw(v);
    Map { w, h, d: d.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect() }
}

/// Largest difference and share of values that differ.
fn bytes(a: &Img, b: &Img) -> (f64, f64) {
    if (a.w, a.h, a.c) != (b.w, b.h, b.c) {
        return (999.0, 1.0);
    }
    let d: Vec<u8> = a.d.iter().zip(&b.d).map(|(x, y)| x.abs_diff(*y)).collect();
    (*d.iter().max().unwrap_or(&0) as f64, d.iter().filter(|&&v| v > 0).count() as f64 / d.len().max(1) as f64)
}

fn floats(a: &Map, b: &Map) -> (f64, f64) {
    if (a.w, a.h) != (b.w, b.h) {
        return (999.0, 1.0);
    }
    let d: Vec<f64> = a.d.iter().zip(&b.d).filter(|(_, y)| y.is_finite()).map(|(x, y)| (x - y).abs() as f64).collect();
    (d.iter().cloned().fold(0.0, f64::max), d.iter().filter(|&&v| v > 1e-3).count() as f64 / d.len().max(1) as f64)
}

#[test]
fn same_as_opencv() {
    let Ok(text) = std::fs::read_to_string(dir().join("cases.json")) else {
        println!("no vectors, nothing compared");
        return;
    };
    let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
    let mut worst: BTreeMap<String, (f64, f64, usize)> = BTreeMap::new();
    let mut time: BTreeMap<String, f64> = BTreeMap::new();
    for c in &cases {
        let op = c["op"].as_str().unwrap();
        let i: Vec<&Value> = c["in"].as_array().unwrap().iter().collect();
        let how = match c["how"].as_str() {
            Some("nearest") => Interp::Nearest,
            Some("cubic") => Interp::Cubic,
            Some("area") => Interp::Area,
            _ => Interp::Linear,
        };
        let pair = |v: &Value| (v[0].as_u64().unwrap() as usize, v[1].as_u64().unwrap() as usize);
        let points = |v: &Value| -> Vec<(i32, i32)> {
            v.as_array().unwrap().iter().map(|p| (p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32)).collect()
        };
        let start = std::time::Instant::now();
        let name = if let Some(h) = c["how"].as_str() { format!("{op} {h}") } else { op.to_string() };
        let r = match op {
            "gray" => bytes(&gray(&img(i[0])), &img(&c["out"])),
            "hsv" => bytes(&hsv(&img(i[0])), &img(&c["out"])),
            "lab" => bytes(&lab(&img(i[0])), &img(&c["out"])),
            "scale" => bytes(&scale(&img(i[0]), c["k"].as_f64().unwrap(), c["k"].as_f64().unwrap(), how), &img(&c["out"])),
            "resize" => bytes(&resize(&img(i[0]), pair(&c["size"]).0, pair(&c["size"]).1, how), &img(&c["out"])),
            "white" => bytes(&in_range(&img(i[0]), &[0, 0, 200], &[180, 60, 255]), &img(&c["out"])),
            "close" => bytes(&close(&img(i[0]), pair(&c["k"]).0, pair(&c["k"]).1), &img(&c["out"])),
            "open" => bytes(&open(&img(i[0]), pair(&c["k"]).0, pair(&c["k"]).1), &img(&c["out"])),
            "median" => bytes(&median(&img(i[0]), 9), &img(&c["out"])),
            "canny" => bytes(&canny(&img(i[0]), 60, 145), &img(&c["out"])),
            "box" => floats(&box_mean(&map(i[0]), 69, 53), &map(&c["out"])),
            "filter" => floats(&filter(&map(i[0]), &map(i[1]).d, 15, 15), &map(&c["out"])),
            "contours" => {
                let mine = find_contours(&img(i[0]), c["outer"].as_bool().unwrap());
                let want = c["out"].as_array().unwrap();
                let bad = mine.iter().zip(want).filter(|(m, w)| {
                    **m != points(&w[0]) || contour_area(m) != w[1].as_f64().unwrap()
                        || contour_area(&convex_hull(m)) != w[2].as_f64().unwrap()
                }).count();
                if mine.len() != want.len() { (999.0, 1.0) } else { (bad as f64, bad as f64 / want.len().max(1) as f64) }
            }
            "blobs" => {
                let row = |b: &Blob| [b.rect.x as f64, b.rect.y as f64, b.rect.w as f64, b.rect.h as f64, b.area as f64, b.centre.0, b.centre.1];
                let mut mine: Vec<_> = blobs(&img(i[0]), c["eight"].as_bool().unwrap()).0.iter().map(row).collect();
                let mut want: Vec<[f64; 7]> = serde_json::from_value(c["out"].clone()).unwrap();
                let order = mine.iter().zip(&want).filter(|(a, b)| a[..5] != b[..5]).count();
                let key = |a: &[f64; 7], b: &[f64; 7]| a.partial_cmp(b).unwrap();
                mine.sort_by(key);
                want.sort_by(key);
                let bad = mine.iter().zip(&want).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| (x - y).abs() > 1e-6)).count();
                if mine.len() != want.len() { (999.0, 1.0) } else { (bad as f64, order as f64 / want.len().max(1) as f64) }
            }
            "shift" => {
                let ((x, y), r) = phase_shift(&img(i[0]), &img(i[1]));
                let w = &c["out"];
                let d = |a: f64, k: usize| (a - w[k].as_f64().unwrap()).abs();
                (d(x, 0).max(d(y, 1)).max(d(r, 2)), 0.0)
            }
            "polygon" => {
                let mut m = Img::new(1600, 900, 1);
                fill_polygon(&mut m, &points(&c["poly"]), 255);
                bytes(&m, &img(&c["out"]))
            }
            "inside" => {
                let bad = points(&c["pts"]).iter().zip(c["out"].as_array().unwrap())
                    .filter(|(p, w)| inside_polygon(&points(&c["poly"]), p.0, p.1) != w.as_bool().unwrap()).count();
                (bad as f64, 0.0)
            }
            "match" | "plain" | "masked" => {
                let (a, b) = (img(i[0]), img(i[1]));
                let start = std::time::Instant::now();
                let m = match op { "match" => match_template(&a, &b), "plain" => match_plain(&a, &b), _ => match_masked(&a, &b, &img(i[2])) };
                *time.entry(format!("{op} {}x{}", if a.w == 1600 { "full" } else { "part" }, a.c)).or_default() += start.elapsed().as_secs_f64();
                let want = map(&c["out"]);
                let (x, y) = (m.min_max(), want.min_max());
                let r = floats(&m, &want);
                if (x.max - y.max).abs() > 1e-3 || (x.max > 0.5 && x.max_at != y.max_at) {
                    println!("{op} {} best {:?} {} wanted {:?} {}", c["name"], x.max_at, x.max, y.max_at, y.max);
                }
                r
            }
            _ => panic!("{op}"),
        };
        *time.entry(name.clone()).or_default() += start.elapsed().as_secs_f64();
        let w = worst.entry(name).or_default();
        *w = (w.0.max(r.0), w.1.max(r.1), w.2 + 1);
    }
    for (k, (a, b, n)) in &worst {
        println!("{k:16} {n:4} cases  worst difference {a:<12.6} differing {:.4} %  {:.0} ms", b * 100.0, time[k] * 1000.0);
    }
    println!("{time:.3?}");
    for (k, (a, b, _)) in &worst {
        let (most, share) = match k.as_str() {
            "blobs" => (0.0, 1.0),                                  // the order may differ, the areas may not
            "lab" => (1.0, 0.01),
            "scale linear" | "resize linear" => (1.0, 0.02),
            "scale cubic" | "resize cubic" => (1.0, 0.12),
            // OpenCV itself is off by up to 0.003 where a window is almost one flat colour (checked against an exact sum)
            "match" => (4e-3, 1e-4),
            "plain" | "masked" | "box" | "filter" => (1e-3, 0.0),
            "shift" => (0.01, 0.0),
            _ => (0.0, 0.0),
        };
        assert!(*a <= most && *b <= share, "{k}: {a} {b}");
    }
}

/// For a closer look: writes our result of every match case next to OpenCV's.
#[test]
#[ignore]
fn write_matches() {
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(dir().join("cases.json")).unwrap()).unwrap();
    for c in cases.iter().filter(|c| c["op"] == "match") {
        let m = match_template(&img(&c["in"][0]), &img(&c["in"][1]));
        let d: Vec<u8> = m.d.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir().join(format!("{}.mine", c["out"]["f"].as_str().unwrap())), d).unwrap();
    }
}
