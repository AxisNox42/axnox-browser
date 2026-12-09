//! Downloads on macOS: not wired to WebKit yet (a later version). Same surface as the
//! Windows module so the panel and settings work.
use crate::platform::Hwnd;
use std::path::PathBuf;

pub fn set_next_id(_n: u64) {}
pub fn set_ask(_on: bool) {}

/// ~/Downloads
pub fn system_folder() -> Option<String> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads").to_string_lossy().into_owned())
}

pub fn set_folder(_wv: &wry::WebView, _dir: Option<&str>) {}
pub fn answer(_id: u64, _path: Option<&str>) -> bool {
    false
}
pub fn pause(_id: u64) {}
pub fn resume(_id: u64) -> bool {
    false
}
pub fn cancel(_id: u64) {}
pub fn forget(_id: u64) {}

pub fn ask_save_path(_owner: Option<Hwnd>, _path: &str) -> Option<String> {
    None
}

/// Folder picker (AppleScript `choose folder`, no extra framework).
pub fn pick_folder(_owner: Option<Hwnd>, start: Option<&str>) -> Option<String> {
    let mut script = String::from("POSIX path of (choose folder");
    if let Some(s) = start {
        script.push_str(&format!(" default location POSIX file \"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")));
    }
    script.push(')');
    let out = std::process::Command::new("osascript").arg("-e").arg(script).output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !p.is_empty()).then_some(p)
}

/// Shows the file selected in Finder.
pub fn show_in_folder(path: &str) {
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
}
