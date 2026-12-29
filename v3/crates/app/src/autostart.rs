//! Open the program when the computer starts, for this user only.
const NAME: &str = "Clash Rekt Bot";

fn program() -> Result<String, String> {
    std::env::current_exe().map(|p| p.display().to_string()).map_err(|e| e.to_string())
}

#[cfg(windows)]
pub fn set(on: bool) -> Result<(), String> {
    let key = windows_registry::CURRENT_USER.create(r"Software\Microsoft\Windows\CurrentVersion\Run").map_err(|e| e.message().to_string())?;
    if on {
        return key.set_string(NAME, format!("\"{}\" --quiet", program()?)).map_err(|e| e.message().to_string());
    }
    let _ = key.remove_value(NAME); // not there is fine
    Ok(())
}

#[cfg(not(windows))]
pub fn set(on: bool) -> Result<(), String> {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").ok_or("The home folder is not known.")?);
    let (path, text) = if cfg!(target_os = "macos") {
        let program = program()?.replace('&', "&amp;").replace('<', "&lt;");
        (home.join("Library/LaunchAgents/clash-rekt-bot.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
            <plist version=\"1.0\"><dict><key>Label</key><string>clash-rekt-bot</string><key>ProgramArguments</key><array><string>{program}</string>\
            <string>--quiet</string></array><key>RunAtLoad</key><true/></dict></plist>\n"))
    } else {
        (home.join(".config/autostart/clash-rekt-bot.desktop"), format!("[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{}\" --quiet\n", program()?))
    };
    if !on {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().expect("has a folder")).and_then(|_| std::fs::write(&path, text)).map_err(|e| e.to_string())
}
