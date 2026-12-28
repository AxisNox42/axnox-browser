//! One running browser per data folder. A second start (a link clicked in another app, the
//! Start menu) hands its URLs to the running one over a named pipe and exits.
//!
//! The pipe only exists once the running browser is up, and the engine keeps its profile
//! locked until that browser has fully exited. A start that comes while the other one is
//! still starting or still closing would find no pipe and then fail to start the engine
//! ("웹 엔진(CEF)을 시작하지 못했습니다"). So the main browser also holds a named mutex for
//! its whole life: a start that finds it taken waits, handing off as soon as the pipe is
//! there, or carrying on as soon as the other one is gone.
//!
//! A closing browser may still accept the pipe, so the start only counts its links as taken when
//! the browser answers that they are open; without an answer it goes on waiting as above.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

/// Tells the waiting start that its links are open.
pub type Done = mpsc::Sender<()>;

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

/// Ends what a start sends (it keeps the pipe open for the answer; older ones just close it).
const END: u8 = 0;

/// A busy browser that hasn't opened the links by then still will: answer anyway, or the start
/// would open them a second time. Longer than closing can take (`exit_watchdog`).
const ANSWER_LIMIT: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(10) };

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
    // Lepton up to 1.2.8 (same pipe name) can only be written to: it never answers
    let answers = std::cell::Cell::new(true);
    let open = || match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) => {
            answers.set(false);
            std::fs::OpenOptions::new().write(true).open(&name)
        }
        p => p,
    };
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
    let mut msg = format!("{}\n", urls.join("\n")).into_bytes();
    if !answers.get() {
        return pipe.write_all(&msg).is_ok();
    }
    msg.push(END);
    // the answer, or the end of the pipe when the browser closes without opening them; not for
    // longer than a living browser takes: a process on its way out can hold the pipe open
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(pipe.write_all(&msg).is_ok() && matches!(pipe.read(&mut [0u8; 1]), Ok(1)));
    });
    rx.recv_timeout(ANSWER_LIMIT + Duration::from_secs(2)).unwrap_or(false)
}

/// Listens for later starts. `on_urls` runs on a worker thread with what they sent; it sends on
/// `Done` once the links are really open, and drops it when they can't be (the browser is closing).
pub fn listen(data: &Path, on_urls: impl Fn(Vec<String>, Done) + Send + Sync + Clone + 'static) {
    let name = HSTRING::from(pipe_name(data));
    std::thread::spawn(move || loop {
        let h = unsafe {
            CreateNamedPipeW(
                &name,
                PIPE_ACCESS_DUPLEX,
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
            let _ = BufReader::new(Read::take(&mut f, 256 * 1024)).read_until(END, &mut buf);
            if buf.last() == Some(&END) {
                buf.pop();
            }
            let urls: Vec<String> =
                String::from_utf8_lossy(&buf).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
            let (done, opened) = mpsc::channel();
            cb(urls, done);
            if opened.recv_timeout(ANSWER_LIMIT) != Err(mpsc::RecvTimeoutError::Disconnected) {
                let _ = f.write_all(b"k");
                let _ = f.sync_all(); // until the start has read it
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
    use std::path::PathBuf;

    /// A data folder name (= pipe name) of its own per test; nothing is created on disk.
    fn data(name: &str) -> PathBuf {
        PathBuf::from(format!(r"C:\lutra-single-test\{}\{name}", std::process::id()))
    }

    fn wait_pipe(data: &Path) {
        let name = HSTRING::from(pipe_name(data));
        let end = Instant::now() + Duration::from_secs(5);
        while !unsafe { WaitNamedPipeW(&name, 100) }.as_bool() {
            assert!(Instant::now() < end, "no pipe");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn urls(u: &[&str]) -> Vec<String> {
        u.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn links_that_were_opened_are_handed_over() {
        let d = data("opened");
        let (tx, rx) = mpsc::channel();
        listen(&d, move |u, done| {
            tx.send(u).unwrap();
            let _ = done.send(());
        });
        wait_pipe(&d);
        assert!(hand_off(&d, &urls(&["https://a.example/", "https://b.example/"])));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), urls(&["https://a.example/", "https://b.example/"]));
        assert!(hand_off(&d, &[]), "no link = just show the window");
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().is_empty());
    }

    /// The bug: a closing browser still took the link and dropped it, and the new start exited.
    #[test]
    fn a_closing_browser_does_not_swallow_the_link() {
        let d = data("closing");
        listen(&d, |_, done| drop(done));
        wait_pipe(&d);
        assert!(!hand_off(&d, &urls(&["https://a.example/"])));
    }

    /// A process on its way out can keep the pipe open with nobody left to answer.
    #[test]
    fn a_browser_that_never_answers_does_not_hold_up_the_start() {
        let d = data("silent");
        let name = HSTRING::from(pipe_name(&d));
        std::thread::spawn(move || {
            let h = unsafe { CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 0, 64 * 1024, 0, None) };
            let _ = unsafe { ConnectNamedPipe(h, None) };
            std::thread::sleep(Duration::from_secs(8));
        });
        wait_pipe(&d);
        let t = Instant::now();
        assert!(!hand_off(&d, &urls(&["https://a.example/"])));
        assert!(t.elapsed() < Duration::from_secs(4), "waited {:?}", t.elapsed());
    }

    /// Lepton up to 1.2.8 has the same pipe name but never answers.
    #[test]
    fn an_old_browser_still_takes_links() {
        let d = data("old-server");
        let name = HSTRING::from(pipe_name(&d));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let h = unsafe {
                CreateNamedPipeW(&name, PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 0, 64 * 1024, 0, None)
            };
            let _ = unsafe { ConnectNamedPipe(h, None) };
            let mut f = unsafe { std::fs::File::from_raw_handle(h.0) };
            let mut buf = String::new();
            let _ = f.read_to_string(&mut buf);
            tx.send(buf).unwrap();
        });
        wait_pipe(&d);
        assert!(hand_off(&d, &urls(&["https://a.example/"])));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "https://a.example/\n");
    }

    #[test]
    fn links_from_an_old_start_are_opened() {
        let d = data("old-client");
        let (tx, rx) = mpsc::channel();
        listen(&d, move |u, done| {
            tx.send(u).unwrap();
            let _ = done.send(());
        });
        wait_pipe(&d);
        let mut p = std::fs::OpenOptions::new().write(true).open(pipe_name(&d)).unwrap();
        p.write_all(b"https://a.example/\n").unwrap();
        drop(p);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), urls(&["https://a.example/"]));
    }
}
