//! Make an update package for the release page and print its entry for "packages" in latest.json:
//! `cargo run -p host --example pack -- <program folder> <program in it> <version> <platform> <output folder> <address of the downloads>`
use host::update::package;
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [folder, program, version, platform, to, url] = &a[..] else {
        eprintln!("pack <program folder> <program in it> <version> <platform, this one is {}> <output folder> <address of the downloads>", package::platform());
        std::process::exit(2);
    };
    let tools = ["runtime/Tools/adb/adb", "runtime/Tools/platform-tools/adb", "runtime/Tools/tesseract/tesseract"];
    let made = package::pack(Path::new(folder), program, &tools, version, platform, Path::new(to)).and_then(|zip| {
        let url = format!("{}/{}", url.trim_end_matches('/'), package::file_name(version, platform));
        package::entry(&zip, &url).map_err(|e| e.to_string())
    });
    match made {
        Ok(e) => println!("{:#}", serde_json::json!({ platform.as_str(): e })),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
