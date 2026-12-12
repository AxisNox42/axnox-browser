//! A tiny log file (`<data>/browser.log`, last run only) and a panic hook that writes to it,
//! since a windows-subsystem app has no console.
use std::io::Write;
use std::fs::File;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static FILE: OnceLock<Mutex<File>> = OnceLock::new();

pub fn init(data: &Path) {
    let _ = std::fs::create_dir_all(data);
    if let Ok(f) = File::create(data.join(lepton::store::files::LOG)) {
        let _ = FILE.set(Mutex::new(f));
    }
    std::panic::set_hook(Box::new(|info| line(&format!("PANIC {info}"))));
}

pub fn line(msg: &str) {
    if let Some(f) = FILE.get() {
        // a panic while writing must not silence the log
        let mut f = f.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(f, "{msg}");
    }
}
