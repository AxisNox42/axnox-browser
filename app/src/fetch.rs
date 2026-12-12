//! Downloads for the app itself, with the system's `curl` (call from another thread).
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
pub(crate) fn curl() -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // the one in System32, not whatever is first in PATH
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut c = Command::new(root.join("System32").join("curl.exe"));
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

#[cfg(not(windows))]
pub(crate) fn curl() -> Command {
    Command::new(PathBuf::from("/usr/bin/curl"))
}

/// Fetches `url` (https only, also after redirects) into `out`.
pub fn to_file(url: &str, out: &Path, max: u64) -> Result<(), String> {
    let r = curl()
        .args(["--fail", "--silent", "--location", "--max-redirs", "5", "--proto", "=https", "--proto-redir", "=https"])
        .args(["--connect-timeout", "15", "--speed-time", "30", "--speed-limit", "100", "--max-filesize"])
        .arg(max.to_string())
        .arg("--output")
        .arg(out)
        .arg("--")
        .arg(url)
        .status()
        .map_err(|e| format!("내려받기를 시작하지 못했습니다: {e}"))?;
    match r.code() {
        Some(0) => Ok(()),
        Some(6 | 7 | 28 | 35) => Err("인터넷에 연결하지 못했습니다".into()),
        Some(22) => Err("서버가 거절했습니다. 잠시 뒤 다시 해 보세요".into()),
        Some(63) => Err("파일이 너무 큽니다".into()),
        c => Err(format!("내려받지 못했습니다 (curl {})", c.unwrap_or(-1))),
    }
}

pub fn text(url: &str, tmp: &Path, max: u64) -> Result<String, String> {
    to_file(url, tmp, max)?;
    let s = std::fs::read_to_string(tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(tmp);
    s
}
