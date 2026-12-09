//! One running browser per data folder. A second start hands its URLs to the running one
//! over a Unix socket in the data folder and exits.
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

fn sock(data: &Path) -> PathBuf {
    data.join("browser.sock")
}

/// Sends `urls` to a browser already running on `data`. True: it took them, so exit.
pub fn hand_off(data: &Path, urls: &[String]) -> bool {
    let Ok(mut s) = UnixStream::connect(sock(data)) else { return false };
    let msg = format!("{}\n", urls.join("\n"));
    s.write_all(msg.as_bytes()).is_ok()
}

/// Listens for later starts; `on_urls` runs on the UI thread with what they sent.
pub fn listen(data: &Path, on_urls: impl Fn(Vec<String>) + Send + Sync + Clone + 'static) {
    let path = sock(data);
    let _ = std::fs::remove_file(&path); // left over from a crash: nobody answers on it
    let Ok(l) = UnixListener::bind(&path) else {
        crate::log::line("single instance: could not open the socket");
        return;
    };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut buf = Vec::new();
            let _ = Read::take(s, 256 * 1024).read_to_end(&mut buf);
            let urls: Vec<String> =
                String::from_utf8_lossy(&buf).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            let cb = on_urls.clone();
            let _ = slint::invoke_from_event_loop(move || cb(urls));
        }
    });
}

/// A command-line argument as something a tab can open: an existing file becomes a
/// file:// URL; anything else is passed on as typed.
pub fn to_url(arg: &str) -> String {
    let p = Path::new(arg);
    if p.is_absolute() && p.exists() {
        if let Ok(u) = url::Url::from_file_path(p) {
            return u.to_string();
        }
    }
    arg.to_string()
}
