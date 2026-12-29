//! Where things are. `app` holds what ships with the program, `data` the settings, logs and saved pictures.
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

fn roots() -> &'static RwLock<(PathBuf, PathBuf)> {
    static R: OnceLock<RwLock<(PathBuf, PathBuf)>> = OnceLock::new();
    R.get_or_init(|| {
        let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        let app = std::env::var_os("CRB_APP_DIR").map(PathBuf::from)
            .or_else(|| exe.ancestors().map(|p| p.join("runtime")).find(|p| p.join("templates").is_dir()))
            .unwrap_or_else(|| exe.join("runtime"));
        let data = std::env::var_os("CRB_INSTANCE_DIR").map(PathBuf::from).unwrap_or_else(|| app.clone());
        RwLock::new((app, data))
    })
}

pub fn set(app: &Path, data: &Path) {
    *roots().write().unwrap() = (app.to_path_buf(), data.to_path_buf());
}

pub fn app(part: &str) -> PathBuf {
    roots().read().unwrap().0.join(part)
}

pub fn data(part: &str) -> PathBuf {
    roots().read().unwrap().1.join(part)
}

/// A file name with the time in it, inside the logs folder: `trader` gives logs/trader_2026-12-29_21-15-13.png
pub fn log_picture(name: &str) -> PathBuf {
    data("logs").join(format!("{name}_{}.png", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")))
}

/// Write a file next to its place and swap it in, so nobody ever reads half of it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("{}.{:?}.tmp", std::process::id(), std::thread::current().id()));
    std::fs::write(&temp, bytes)?;
    for attempt in 0.. {
        match std::fs::rename(&temp, path) {
            Ok(()) => return Ok(()),
            Err(e) if attempt == 19 => {
                let _ = std::fs::remove_file(&temp);
                return Err(e);
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    unreachable!()
}
