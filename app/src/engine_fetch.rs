//! The downloadable engine (CEF), seen from the WebView2 build (`lepton-webview.exe`), which runs
//! while the engine isn't there yet: fetch it in the background, check it, unpack it, then offer
//! to restart into it. The CEF build only tidies old engine versions.
//! See docs/Plans/2026-12-13_engine-download_spec.md.
use crate::events::{push, Ev};
use lepton::engine_pkg::{self as pkg, Manifest, State};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Set by "다시 받기": the waiting worker starts over now.
static RETRY: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The installed layout has the engine build next to us (`lepton.dll`); a plain development build
/// of the WebView2 app doesn't fetch 130 MB unless a test points it at a server.
pub fn wanted() -> bool {
    if cfg!(feature = "cef") {
        return on_previous();
    }
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("lepton.dll"))).is_some_and(|p| p.is_file());
    beside || std::env::var_os("LEPTON_ENGINE_URL").is_some()
}

/// Set by the engine build at start: the engine version it actually runs on.
pub const RUNNING_ENV: &str = "LEPTON_ENGINE_RUNNING";

/// The engine build runs on the previous build of the same CEF release (after an engine rebuild,
/// e.g. 158.0.7 → 158.0.7-codecs): fetch the new one in the background and offer a restart.
pub fn on_previous() -> bool {
    std::env::var(RUNNING_ENV).is_ok_and(|v| v != pkg::builtin().version)
}

/// Starts the background worker once (WebView2 build). Its progress arrives as `Ev::Engine`.
pub fn start() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let m = pkg::builtin();
        let root = pkg::root();
        let mut attempt = 0;
        loop {
            let state = match fetch(&m, &root) {
                Ok(()) => State::Ready,
                Err(e) => State::Failed(e),
            };
            let done = state == State::Ready;
            send(state);
            if done {
                // the engine build still has the previous engine loaded: tidy it at the next start
                if !cfg!(feature = "cef") {
                    pkg::cleanup_old(&root, &m.version);
                }
                break;
            }
            // wait for the next try, or for "다시 받기"
            let Some(wait) = pkg::retry_delay(attempt) else {
                wait_retry(None);
                attempt = 0;
                continue;
            };
            attempt += 1;
            wait_retry(Some(wait));
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

/// "다시 받기" in Settings: try again now.
pub fn retry() {
    RETRY.store(true, Ordering::SeqCst);
    start();
}

fn wait_retry(limit: Option<Duration>) {
    let until = limit.map(|d| Instant::now() + d);
    while !RETRY.swap(false, Ordering::SeqCst) {
        if until.is_some_and(|u| Instant::now() >= u) {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn send(s: State) {
    let _ = slint::invoke_from_event_loop(move || push(Ev::Engine(s)));
}

fn fetch(m: &Manifest, root: &std::path::Path) -> Result<(), String> {
    if pkg::is_ready(root, &m.version) {
        return Ok(());
    }
    std::fs::create_dir_all(root).map_err(|e| format!("엔진 폴더를 만들지 못했습니다: {e}"))?;
    let part = pkg::part_path(root, &m.version);
    download(m, &part)?;
    send(State::Verifying);
    if let Err(e) = pkg::verify(&part, m) {
        // a bad file must not be resumed: start over next time
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    send(State::Unpacking);
    pkg::install(&part, root, &m.version)
}

/// curl into `part`, resuming what an earlier try left; progress from the file's size.
fn download(m: &Manifest, part: &std::path::Path) -> Result<(), String> {
    let total = m.size;
    if total > 0 && std::fs::metadata(part).is_ok_and(|md| md.len() == total) {
        return Ok(());
    }
    let mut child = crate::fetch::curl()
        .args(["--fail", "--silent", "--location", "--max-redirs", "5"])
        .args(["--connect-timeout", "15", "--speed-time", "60", "--speed-limit", "1000", "--continue-at", "-"])
        // tests point LEPTON_ENGINE_URL at a local server
        .args(if std::env::var_os("LEPTON_ENGINE_URL").is_some() { &[][..] } else { &["--proto", "=https", "--proto-redir", "=https"][..] })
        .arg("--output")
        .arg(part)
        .arg("--")
        .arg(pkg::url(m))
        .spawn()
        .map_err(|e| format!("받기를 시작하지 못했습니다: {e}"))?;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        let got = std::fs::metadata(part).map(|md| md.len()).unwrap_or(0);
        send(State::Downloading { got, total });
        std::thread::sleep(Duration::from_millis(500));
    };
    match status.code() {
        Some(0) => Ok(()),
        // 33: the server can't resume (or the file is already whole): start over
        Some(33) | Some(36) => {
            let _ = std::fs::remove_file(part);
            Err("이어 받지 못해 처음부터 다시 받습니다".into())
        }
        Some(6 | 7 | 28 | 35) => Err("인터넷에 연결하지 못했습니다".into()),
        Some(22) => Err("서버가 엔진 파일을 주지 않았습니다".into()),
        c => Err(format!("받지 못했습니다 (curl {})", c.unwrap_or(-1))),
    }
}

/// Starts Lepton again through `lepton.exe` (which now finds the engine) once this process has
/// gone, so the new start doesn't just hand its links to us. The caller quits right after.
pub fn restart(data_dir: Option<&std::path::Path>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let target: PathBuf = exe.with_file_name("lepton.exe");
    let target = if target.is_file() { target } else { exe };
    let mut c = std::process::Command::new(target);
    c.arg("--wait-pid").arg(std::process::id().to_string());
    if let Some(d) = data_dir {
        c.arg("--data-dir").arg(d);
    }
    c.spawn().map(|_| ()).map_err(|e| format!("다시 시작하지 못했습니다: {e}"))
}

/// `--wait-pid <pid>` (from [`restart`]): wait up to 15 s for that process to end.
#[cfg(windows)]
pub fn wait_for(pid: u32) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 15_000) == WAIT_TIMEOUT;
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
pub fn wait_for(_pid: u32) {}
