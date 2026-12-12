//! Downloads on macOS: WebKit's own download (through wry) — where to save, started and
//! finished reach the app's panel. WebKit gives no progress, pause or resume, so a download
//! shows as running until it ends; cancel only hides it.
use crate::events::{push, DlEv, Ev};
use crate::platform::Hwnd;
use lepton::downloads::State;
use lepton::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static ASK: Cell<bool> = const { Cell::new(false) };
    static FOLDER: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Running downloads by url (WebKit reports the end by url).
    static RUNNING: RefCell<HashMap<String, VecDeque<u64>>> = RefCell::new(HashMap::new());
    /// Downloads the user cancelled: their end is not reported.
    static DROPPED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

pub fn set_next_id(n: u64) {
    NEXT.with(|c| c.set(c.get().max(n)));
}
pub fn set_ask(on: bool) {
    ASK.with(|a| a.set(on));
}

/// ~/Downloads
pub fn system_folder() -> Option<String> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads").to_string_lossy().into_owned())
}

pub fn set_folder(_wv: &wry::WebView, dir: Option<&str>) {
    FOLDER.with(|f| *f.borrow_mut() = dir.map(PathBuf::from));
}

/// `dir/name`, or `name (1).ext`… when it is taken.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let (base, ext) = match name.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut p = dir.join(name);
    let mut n = 1;
    while p.exists() {
        p = dir.join(format!("{base} ({n}){ext}"));
        n += 1;
    }
    p
}

/// wry's "download started": picks the place, tells the app. false = don't download.
pub fn started(tab: TabId, url: String, path: &mut PathBuf) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "download".into());
    if ASK.with(Cell::get) {
        match ask_save_path(None, &path.to_string_lossy()) {
            Some(p) => *path = PathBuf::from(p),
            None => return false,
        }
    } else if let Some(dir) = FOLDER.with(|f| f.borrow().clone()).filter(|d| d.is_dir()) {
        *path = unique(&dir, &name);
    }
    let id = NEXT.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    });
    RUNNING.with(|r| r.borrow_mut().entry(url.clone()).or_default().push_back(id));
    let p = path.to_string_lossy().into_owned();
    push(Ev::Dl(DlEv::Started { id, tab, url, path: p.clone(), total: None }));
    push(Ev::Dl(DlEv::State { id, state: State::Running, reason: String::new(), path: p, received: 0, total: None }));
    true
}

/// wry's "download completed".
pub fn completed(url: String, path: Option<PathBuf>, ok: bool) {
    let Some(id) = RUNNING.with(|r| {
        let mut r = r.borrow_mut();
        let q = r.get_mut(&url)?;
        let id = q.pop_front();
        if q.is_empty() {
            r.remove(&url);
        }
        id
    }) else {
        return;
    };
    if DROPPED.with(|d| {
        let mut d = d.borrow_mut();
        let had = d.contains(&id);
        d.retain(|x| *x != id);
        had
    }) {
        if let Some(p) = &path {
            let _ = std::fs::remove_file(p);
        }
        return;
    }
    let p = path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    let (state, reason) = if ok { (State::Done, String::new()) } else { (State::Failed, "받지 못했습니다".to_string()) };
    push(Ev::Dl(DlEv::State { id, state, reason, path: p, received: size, total: ok.then_some(size) }));
}

pub fn answer(_id: u64, _path: Option<&str>) -> bool {
    false
}
pub fn pause(_id: u64) {}
pub fn resume(_id: u64) -> bool {
    false
}
/// WebKit can't stop it from here: forget it and delete the file when it ends.
pub fn cancel(id: u64) {
    DROPPED.with(|d| d.borrow_mut().push(id));
    push(Ev::Dl(DlEv::State { id, state: State::Cancelled, reason: String::new(), path: String::new(), received: 0, total: None }));
}
pub fn forget(_id: u64) {}

fn quote(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Save dialog (AppleScript `choose file name`).
pub fn ask_save_path(_owner: Option<Hwnd>, path: &str) -> Option<String> {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = p.parent().map(|d| d.to_string_lossy().into_owned()).filter(|d| !d.is_empty()).or_else(system_folder)?;
    let script = format!(
        "POSIX path of (choose file name default name \"{}\" default location POSIX file \"{}\")",
        quote(&name),
        quote(&dir)
    );
    let out = std::process::Command::new("osascript").arg("-e").arg(script).output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !p.is_empty()).then_some(p)
}

/// Folder picker (AppleScript `choose folder`, no extra framework).
pub fn pick_folder(_owner: Option<Hwnd>, start: Option<&str>) -> Option<String> {
    let mut script = String::from("POSIX path of (choose folder");
    if let Some(s) = start {
        script.push_str(&format!(" default location POSIX file \"{}\"", quote(s)));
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

#[cfg(test)]
mod tests {
    #[test]
    fn unique_names() {
        let d = std::env::temp_dir().join(format!("axb-dl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.zip"), b"").unwrap();
        assert_eq!(super::unique(&d, "a.zip"), d.join("a (1).zip"));
        assert_eq!(super::unique(&d, "b.zip"), d.join("b.zip"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}

/// Extensions are not offered on macOS yet, so nothing asks for a file.
pub fn pick_file(_owner: Option<Hwnd>, _title: &str, _pattern: &str) -> Option<String> {
    None
}
