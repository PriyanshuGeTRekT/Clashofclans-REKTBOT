//! The files of the page: built into the program, or read from the folder with the pictures of the game.
use core3::paths;
use std::borrow::Cow;

pub struct File {
    pub kind: &'static str,
    pub data: Cow<'static, [u8]>,
    /// may be kept by the browser
    pub keep: bool,
}

macro_rules! built_in {
    ($($name:literal $kind:literal),* $(,)?) => {
        fn built_in(name: &str) -> Option<File> {
            match name {
                $($name => Some(File { kind: $kind, data: Cow::Borrowed(include_bytes!(concat!("../../../ui/", $name))), keep: false }),)*
                _ => None,
            }
        }
    };
}

built_in! {
    "index.html" "text/html; charset=utf-8", "app.css" "text/css; charset=utf-8", "app.js" "text/javascript; charset=utf-8",
    "art.js" "text/javascript; charset=utf-8", "logo.svg" "image/svg+xml",
}

/// Only plain names inside the folder: no way up, no drive, no hidden files.
fn safe(path: &str) -> bool {
    !path.is_empty() && path.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)))
}

pub fn get(path: &str) -> Option<File> {
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        return built_in("index.html");
    }
    if let Some(f) = built_in(path) {
        return Some(f);
    }
    let (part, kind) = if let Some(p) = path.strip_prefix("pic/") {
        let scene = p.starts_with("assets/scenes/") && p.ends_with(".jpg");
        let drawn = (p.starts_with("templates/") || p.starts_with("assets/")) && p.ends_with(".png");
        (scene || drawn).then_some((p.to_string(), if scene { "image/jpeg" } else { "image/png" }))?
    } else {
        let p = path.strip_prefix("font/").filter(|p| p.ends_with(".ttf"))?;
        (format!("assets/{p}"), "font/ttf")
    };
    let data = safe(&part).then(|| std::fs::read(paths::app(&part)).ok())??;
    Some(File { kind, data: Cow::Owned(data), keep: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_its_folder() {
        for bad in ["pic/templates/../profiles/config.json", "pic/templates/../../x.png", "pic/profiles/a.png", "pic/templates//a.png",
            "pic/templates/C:/a.png", "pic/templates/..\\a.png", "font/../profiles/config.json", "profiles/config.json", "pic/templates/.a.png", "pic/templates/a.jpg", "pic/assets/scenes/../a.jpg"] {
            assert!(get(bad).is_none(), "{bad}");
        }
        assert!(!safe("templates/../a.png") && safe("templates/tabs/troop_archer.png"));
        assert_eq!(get("/").unwrap().kind, "text/html; charset=utf-8");
    }
}
