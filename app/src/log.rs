//! A tiny log file (`<data>/browser.log`, last run only) and a panic hook that writes to it,
//! since a windows-subsystem app has no console.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init(data: &Path) {
    let _ = std::fs::create_dir_all(data);
    let p = data.join("browser.log");
    let _ = std::fs::write(&p, "");
    let _ = PATH.set(p);
    std::panic::set_hook(Box::new(|info| line(&format!("PANIC {info}"))));
}

pub fn line(msg: &str) {
    if let Some(p) = PATH.get() {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(p) {
            let _ = writeln!(f, "{msg}");
        }
    }
}
