//! One running browser per data folder. A second start (a link clicked in another app, the
//! Start menu) hands its URLs to the running one over a named pipe and exits.
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// The pipe of the browser that uses this data folder (test instances with `--data-dir`
/// get their own).
fn pipe_name(data: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!(r"\\.\pipe\axnox-browser-{h:016x}")
}

/// Sends `urls` to a browser already running on `data`. True: it took them, so exit.
pub fn hand_off(data: &Path, urls: &[String]) -> bool {
    let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(pipe_name(data)) else { return false };
    // let the running browser come to the front
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    // "\n" alone = just show the window
    let msg = format!("{}\n", urls.join("\n"));
    pipe.write_all(msg.as_bytes()).is_ok()
}

/// Listens for later starts; `on_urls` runs on the UI thread with what they sent.
pub fn listen(data: &Path, on_urls: impl Fn(Vec<String>) + Send + Sync + Clone + 'static) {
    let name = HSTRING::from(pipe_name(data));
    std::thread::spawn(move || loop {
        let h = unsafe {
            CreateNamedPipeW(
                &name,
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                0,
                64 * 1024,
                0,
                None,
            )
        };
        if h.is_invalid() {
            crate::log::line("single instance: could not create the pipe");
            return;
        }
        // ERROR_PIPE_CONNECTED (client came first) is also fine
        let _ = unsafe { ConnectNamedPipe(h, None) };
        let mut f = unsafe { std::fs::File::from_raw_handle(h.0) };
        let mut buf = Vec::new();
        let _ = Read::take(&mut f, 256 * 1024).read_to_end(&mut buf);
        drop(f);
        let urls: Vec<String> =
            String::from_utf8_lossy(&buf).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        let cb = on_urls.clone();
        let _ = slint::invoke_from_event_loop(move || cb(urls));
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
