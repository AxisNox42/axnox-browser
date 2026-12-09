//! Default browser on macOS: the app bundle declares http/https in Info.plist; the user picks
//! it in System Settings > Desktop & Dock > Default web browser.
pub fn register() -> Result<(), String> {
    Ok(())
}

pub fn unregister() {}

pub fn is_default() -> bool {
    false
}

pub fn open_settings() {
    let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.Desktop-Settings.extension").spawn();
}
