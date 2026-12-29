//! adb, the program that talks to Android. The installer for Windows brings it and Linux has a package for it. Everywhere
//! else it is fetched from Google once, when it is needed and not on this computer.
use crate::update::net::Net;
use core3::{paths, say};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;

pub(crate) const PLACE: &str = "https://dl.google.com/android/repository/platform-tools-latest-";
const MOST: u64 = 100_000_000;

/// True when adb is there now.
pub fn get_adb() -> bool {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if core3::device::adb_program().is_some() {
        return true;
    }
    if cfg!(all(target_os = "linux", not(target_arch = "x86_64"))) {
        say!("[ADB] Google has no adb for this kind of computer. Install it with: sudo apt install adb");
        return false;
    }
    let system = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    say!("[ADB] adb is missing, getting it from Google (about 15 MB)");
    let done = download(&format!("{PLACE}{system}.zip")).and_then(|zip| unpack(&zip, &paths::app("Tools")));
    if let Err(e) = &done {
        say!("[ADB] adb could not be downloaded: {}", e.replace("GitHub", "Google"));
    }
    done.is_ok()
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let mut d = vec![];
    Net::new(env!("CARGO_PKG_VERSION")).open(url)?.take(MOST).read_to_end(&mut d).map_err(|e| format!("the download stopped: {e}"))?;
    Ok(d)
}

/// Only adb with its libraries and licence; adb itself last, because that is what others look for.
fn unpack(zip: &[u8], to: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("the download is damaged ({e})");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| bad(&e))?;
    let adb = if cfg!(windows) { "platform-tools/adb.exe" } else { "platform-tools/adb" };
    let wanted = |n: &str| ["platform-tools/AdbWinApi.dll", "platform-tools/AdbWinUsbApi.dll", "platform-tools/NOTICE.txt", "platform-tools/lib64/libc++.so"].contains(&n);
    let mut names: Vec<String> = z.file_names().flatten().map(|n| n.into_owned()).filter(|n| wanted(n)).collect();
    names.push(adb.into());
    for n in names {
        let mut d = vec![];
        z.by_name(&n).map_err(|e| bad(&e))?.take(MOST).read_to_end(&mut d).map_err(|e| bad(&e))?;
        let path = to.join(&n);
        let part = path.with_extension("part");
        path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&part, &d)).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755));
        }
        std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn takes_only_adb_out_of_the_download() {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for n in ["platform-tools/adb", "platform-tools/adb.exe", "platform-tools/NOTICE.txt", "platform-tools/fastboot", "../outside"] {
            w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(n.as_bytes()).unwrap();
        }
        let zip = w.finish().unwrap().into_inner();
        let to = std::env::temp_dir().join(format!("crb-tools-{}", std::process::id()));
        unpack(&zip, &to).unwrap();
        let mut got: Vec<_> = std::fs::read_dir(to.join("platform-tools")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        got.sort();
        assert_eq!(got, ["NOTICE.txt", if cfg!(windows) { "adb.exe" } else { "adb" }]);
        assert!(unpack(b"not a zip", &to).is_err());
        std::fs::remove_dir_all(to).unwrap();
    }
}
