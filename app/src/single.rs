//! One running browser per data folder. A second start (a link clicked in another app, the
//! Start menu) hands its URLs to the running one over a named pipe and exits.
//!
//! The pipe only exists once the running browser is up, and the engine keeps its profile
//! locked until that browser has fully exited. A start that comes while the other one is
//! still starting or still closing would find no pipe and then fail to start the engine
//! ("웹 엔진(CEF)을 시작하지 못했습니다"). So the main browser also holds a named mutex for
//! its whole life: a start that finds it taken waits, handing off as soon as the pipe is
//! there, or carrying on as soon as the other one is gone.
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// The pipe of the browser that uses this data folder (test instances with `--data-dir`
/// get their own).
fn pipe_name(data: &Path) -> String {
    format!(r"\\.\pipe\lepton-{:016x}", key(data))
}

fn key(data: &Path) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

/// How long a start waits for another browser on the same data folder that is still starting
/// or closing.
const WAIT_OTHER: Duration = Duration::from_secs(20);

/// Hands `urls` to the browser already running on `data` (waiting for one that is starting or
/// closing). True: it took them, so exit. False: this is the main browser now.
pub fn claim(data: &Path, urls: &[String]) -> bool {
    if hand_off(data, urls) {
        return true;
    }
    let name = HSTRING::from(format!(r"Local\lepton-main-{:016x}", key(data)));
    // owned until this process exits (the handle is never closed)
    let Ok(m) = (unsafe { CreateMutexW(None, true, &name) }) else { return false };
    if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return false;
    }
    crate::log::line("single instance: another start is still running, waiting");
    let end = Instant::now() + WAIT_OTHER;
    while Instant::now() < end {
        if hand_off(data, urls) {
            return true;
        }
        let w = unsafe { WaitForSingleObject(m, 200) };
        if w == WAIT_OBJECT_0 || w == WAIT_ABANDONED {
            crate::log::line("single instance: the other one has exited");
            return false;
        }
    }
    crate::log::line("single instance: gave up waiting");
    false
}

/// Sends `urls` to a browser already running on `data`. True: it took them, so exit.
fn hand_off(data: &Path, urls: &[String]) -> bool {
    let name = pipe_name(data);
    let open = || std::fs::OpenOptions::new().write(true).open(&name);
    let mut pipe = match open() {
        Ok(p) => p,
        // every pipe instance busy (the browser is between two starts): wait for the next one
        Err(e) if e.raw_os_error() == Some(231) => {
            let _ = unsafe { WaitNamedPipeW(&HSTRING::from(name.as_str()), 2000) };
            match open() {
                Ok(p) => p,
                Err(_) => return false,
            }
        }
        Err(_) => return false,
    };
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
        // read on another thread so the next pipe instance is there right away
        let mut f = unsafe { std::fs::File::from_raw_handle(h.0) };
        let cb = on_urls.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = Read::take(&mut f, 256 * 1024).read_to_end(&mut buf);
            drop(f);
            let urls: Vec<String> =
                String::from_utf8_lossy(&buf).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            let _ = slint::invoke_from_event_loop(move || cb(urls));
        });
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
