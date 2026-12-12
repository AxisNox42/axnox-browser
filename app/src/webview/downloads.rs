//! WebView2 downloads: hides the engine's own download popup and reports each download
//! to the app (started / progress / state), keeps the operations for pause, resume and
//! cancel, and the Windows dialogs for picking where files go.
use crate::events::{push, DlEv, Ev};
use lepton::downloads::State;
use lepton::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PWSTR};

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// Whether to ask where to save each download (from the settings).
    static ASK: Cell<bool> = const { Cell::new(false) };
    static OPS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
    /// Downloads waiting for the save dialog: their start event is held with a deferral.
    static WAITING: RefCell<HashMap<u64, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral)>> = RefCell::new(HashMap::new());
    /// Running downloads, checked by `WATCHDOG`: (bytes last seen, when they last changed,
    /// whether the engine retried it). A download a new window started loses its events when
    /// the engine closes that window, so progress is also read here.
    static WATCHED: RefCell<HashMap<u64, (u64, std::time::Instant, bool)>> = RefCell::new(HashMap::new());
    static WATCHDOG: slint::Timer = slint::Timer::default();
}

/// Checks running downloads: reports progress and the real state, and gives up on a retried one
/// that hangs with no byte for `DOWNLOAD_STALL` (it stays in the list as failed, "retry" starts over).
fn check_downloads() {
    use lepton::tuning::DOWNLOAD_STALL;
    let ids: Vec<u64> = WATCHED.with(|r| r.borrow().keys().copied().collect());
    for id in ids {
        let Some(op) = OPS.with(|o| o.borrow().get(&id).cloned()) else {
            WATCHED.with(|r| r.borrow_mut().remove(&id));
            continue;
        };
        let (state, reason) = unsafe { state_of(&op) };
        let (received, total) = unsafe { bytes(&op) };
        if state != State::Running {
            WATCHED.with(|r| r.borrow_mut().remove(&id));
            let mut p = PWSTR::null();
            let _ = unsafe { op.ResultFilePath(&mut p) };
            push(Ev::Dl(DlEv::State { id, state, reason, path: take(p), received, total }));
            continue;
        }
        let (moved, stalled) = WATCHED.with(|r| {
            let mut r = r.borrow_mut();
            let e = r.entry(id).or_insert((received, std::time::Instant::now(), false));
            let moved = e.0 != received;
            if moved {
                e.0 = received;
                e.1 = std::time::Instant::now();
            }
            (moved, e.2 && e.1.elapsed() >= DOWNLOAD_STALL)
        });
        if moved {
            push(Ev::Dl(DlEv::Progress { id, received, total }));
        } else if let Some(len) = finished_file(&op, total) {
            // the operation went quiet (its window was closed by the engine) but the
            // file is there in full: it is done
            WATCHED.with(|r| r.borrow_mut().remove(&id));
            OPS.with(|o| o.borrow_mut().remove(&id));
            let mut p = PWSTR::null();
            let _ = unsafe { op.ResultFilePath(&mut p) };
            push(Ev::Dl(DlEv::State { id, state: State::Done, reason: String::new(), path: take(p), received: len, total: total.or(Some(len)) }));
            continue;
        }
        if stalled {
            WATCHED.with(|r| r.borrow_mut().remove(&id));
            // drop it first so its "cancelled" event no longer speaks for the list entry
            OPS.with(|o| o.borrow_mut().remove(&id));
            let _ = unsafe { op.Cancel() };
            push(Ev::Dl(DlEv::State { id, state: State::Failed, reason: "연결이 끊겨 멈춤".into(), path: String::new(), received, total }));
        }
    }
    if WATCHED.with(|r| r.borrow().is_empty()) {
        WATCHDOG.with(|t| t.stop());
    }
}

/// The size of the result file when it is there in full. While a download runs the engine
/// writes to a `.crdownload` file and only gives it the final name at the end.
fn finished_file(op: &ICoreWebView2DownloadOperation, total: Option<u64>) -> Option<u64> {
    let mut p = PWSTR::null();
    let _ = unsafe { op.ResultFilePath(&mut p) };
    let path = take(p);
    let len = std::fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
    (total.is_none_or(|t| t == len) && len > 0).then_some(len)
}

/// Starts checking download `id` (`retried`: the engine announced it again).
fn watch_poll(id: u64, received: u64, retried: bool) {
    WATCHED.with(|r| {
        let mut r = r.borrow_mut();
        let e = r.entry(id).or_insert((received, std::time::Instant::now(), retried));
        e.2 |= retried;
    });
    WATCHDOG.with(|t| {
        if !t.running() {
            t.start(slint::TimerMode::Repeated, lepton::tuning::DOWNLOAD_POLL, check_downloads);
        }
    });
}

/// New downloads get ids from here on (after the ones in the saved list).
pub fn set_next_id(n: u64) {
    NEXT.with(|c| c.set(c.get().max(n)));
}

pub fn set_ask(on: bool) {
    ASK.with(|a| a.set(on));
}

pub use super::dialogs::*;

fn take(p: PWSTR) -> String {
    CoTaskMemPWSTR::from(p).to_string()
}


/// Where the profile saves downloads (None: the Windows Downloads folder).
pub fn set_folder(wv: &ICoreWebView2, dir: Option<&str>) {
    let dir = match dir {
        Some(d) => d.to_string(),
        None => match system_folder() {
            Some(d) => d,
            None => return,
        },
    };
    unsafe {
        if let Ok(p) = wv.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) {
            if let Err(e) = p.SetDefaultDownloadFolderPath(&HSTRING::from(dir.as_str())) {
                crate::log::line(&format!("download folder {dir}: {e}"));
            }
        }
    }
}

fn reason_text(r: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> &'static str {
    match r {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => "폴더에 쓸 수 없음",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "디스크 공간 부족",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG => "파일 이름이 너무 김",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE => "파일이 너무 큼",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS => "바이러스가 있어 차단됨",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "보안 검사에서 차단됨",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY => "정책으로 차단됨",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_HASH_MISMATCH | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_SHORT => "받은 파일이 손상됨",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_FAILED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TRANSIENT_ERROR => "파일을 쓰지 못함",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED => "인터넷 연결 끊김",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT => "응답 시간 초과",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST => "네트워크 오류",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN => "서버가 거부함 (로그인 필요)",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM => "서버 인증서 문제",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT => "서버에 파일이 없음",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE => "서버 오류",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN => "앱이 닫혀 중단됨",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_DOWNLOAD_PROCESS_CRASHED => "다운로드 프로세스 오류",
        _ => "",
    }
}

/// (received, total) of an operation; total None when unknown.
unsafe fn bytes(op: &ICoreWebView2DownloadOperation) -> (u64, Option<u64>) {
    let (mut got, mut all) = (0i64, 0i64);
    let _ = op.BytesReceived(&mut got);
    let _ = op.TotalBytesToReceive(&mut all);
    (got.max(0) as u64, (all > 0).then_some(all as u64))
}

unsafe fn state_of(op: &ICoreWebView2DownloadOperation) -> (State, String) {
    let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
    let _ = op.State(&mut st);
    let mut r = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    let _ = op.InterruptReason(&mut r);
    match st {
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => (State::Done, String::new()),
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => (State::Paused, String::new()),
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => (State::Cancelled, String::new()),
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => (State::Failed, reason_text(r).to_string()),
        _ => (State::Running, String::new()),
    }
}

/// Whether `op` downloads `url` into `path` (a retry the engine announced as a new operation).
unsafe fn same_file(op: &ICoreWebView2DownloadOperation, url: &str, path: &str) -> bool {
    let mut p = PWSTR::null();
    let _ = op.Uri(&mut p);
    let u = take(p);
    let mut p = PWSTR::null();
    let _ = op.ResultFilePath(&mut p);
    let f = take(p);
    !url.is_empty() && u == url && f.eq_ignore_ascii_case(path)
}

/// Reports progress and state changes of `op` as download `id`.
unsafe fn watch(op: &ICoreWebView2DownloadOperation, id: u64) -> windows::core::Result<()> {
    let mut t = Default::default();
    op.add_BytesReceivedChanged(
        &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
            if let Some(op) = op {
                let (received, total) = bytes(&op);
                push(Ev::Dl(DlEv::Progress { id, received, total }));
            }
            Ok(())
        })),
        &mut t,
    )?;
    op.add_StateChanged(
        &StateChangedEventHandler::create(Box::new(move |op, _| {
            if let Some(op) = op {
                // a replaced operation (the engine's retry took over) no longer speaks for `id`
                if !OPS.with(|o| o.borrow().get(&id).is_some_and(|x| *x == op)) {
                    return Ok(());
                }
                let (state, reason) = state_of(&op);
                let mut p = PWSTR::null();
                let _ = op.ResultFilePath(&mut p);
                let (received, total) = bytes(&op);
                push(Ev::Dl(DlEv::State { id, state, reason, path: take(p), received, total }));
            }
            Ok(())
        })),
        &mut t,
    )
}

/// Listens for downloads started by this page.
pub unsafe fn hook(wv: &ICoreWebView2, tab: TabId) -> windows::core::Result<()> {
    let Ok(wv4) = wv.cast::<ICoreWebView2_4>() else { return Ok(()) };
    let mut token = Default::default();
    // The engine's own download flyout (Edge's "다운로드" box) can still open by other paths
    // (its Ctrl+J when our shortcut check misses, an extension, a page): close it at once
    // and show our panel instead.
    if let Ok(wv9) = wv.cast::<ICoreWebView2_9>() {
        wv9.add_IsDefaultDownloadDialogOpenChanged(
            &IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(move |s, _| {
                let Some(s) = s.and_then(|s| s.cast::<ICoreWebView2_9>().ok()) else { return Ok(()) };
                let mut open = BOOL(0);
                s.IsDefaultDownloadDialogOpen(&mut open)?;
                if open.as_bool() {
                    s.CloseDefaultDownloadDialog()?;
                    push(Ev::Key(tab, lepton::keys::Shortcut::Downloads));
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    wv4.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // our panel shows it: no engine popup
            args.SetHandled(true)?;
            let op = args.DownloadOperation()?;
            let mut p = PWSTR::null();
            op.Uri(&mut p)?;
            let url = take(p);
            let mut p = PWSTR::null();
            args.ResultFilePath(&mut p)?;
            let path = take(p);
            // The engine retries a dropped download by itself and announces it again, as the
            // same operation or as a new one for the same address and file: either way it keeps
            // its id and place in the list (a real second download gets a "(1)" file name).
            let again = OPS.with(|o| {
                let o = o.borrow();
                o.iter().find(|(_, x)| **x == op).map(|(id, _)| (*id, true)).or_else(|| {
                    o.iter().find(|(_, x)| same_file(x, &url, &path)).map(|(id, _)| (*id, false))
                })
            });
            if let Some((id, same)) = again {
                if !same {
                    watch(&op, id)?;
                    OPS.with(|o| o.borrow_mut().insert(id, op.clone()));
                }
                let (received, total) = bytes(&op);
                watch_poll(id, received, true);
                push(Ev::Dl(DlEv::State { id, state: State::Running, reason: String::new(), path, received, total }));
                return Ok(());
            }
            let id = NEXT.with(|c| c.replace(c.get() + 1));
            let (_, total) = bytes(&op);
            watch(&op, id)?;
            OPS.with(|o| o.borrow_mut().insert(id, op));
            watch_poll(id, 0, false);
            push(Ev::Dl(DlEv::Started { id, tab, url, path, total }));
            if ASK.with(Cell::get) {
                let d = args.GetDeferral()?;
                WAITING.with(|w| w.borrow_mut().insert(id, (args.clone(), d)));
                push(Ev::Dl(DlEv::Ask(id)));
            }
            Ok(())
        })),
        &mut token,
    )
}

/// Lets a held download go on to `path`, or cancels it (None). True if it was waiting.
pub fn answer(id: u64, path: Option<&str>) -> bool {
    let Some((args, d)) = WAITING.with(|w| w.borrow_mut().remove(&id)) else { return false };
    unsafe {
        match path {
            Some(p) => {
                let _ = args.SetResultFilePath(&HSTRING::from(p));
            }
            None => {
                let _ = args.SetCancel(true);
            }
        }
        let _ = d.Complete();
    }
    if path.is_none() {
        forget(id);
    }
    true
}

pub fn pause(id: u64) {
    with_op(id, |op| unsafe {
        let _ = op.Pause();
    });
}

/// Resumes a paused or interrupted download. False when the engine can't (start over).
pub fn resume(id: u64) -> bool {
    let ok = with_op(id, |op| unsafe {
        let mut can = BOOL(0);
        let _ = op.CanResume(&mut can);
        can.as_bool() && op.Resume().is_ok()
    })
    .unwrap_or(false);
    if ok {
        watch_poll(id, 0, false);
    }
    ok
}

pub fn cancel(id: u64) {
    answer(id, None);
    with_op(id, |op| unsafe {
        let _ = op.Cancel();
    });
}

/// Drops the operation (finished and no longer resumable, or removed from the list).
pub fn forget(id: u64) {
    OPS.with(|o| o.borrow_mut().remove(&id));
    WATCHED.with(|r| r.borrow_mut().remove(&id));
}

fn with_op<R>(id: u64, f: impl FnOnce(&ICoreWebView2DownloadOperation) -> R) -> Option<R> {
    let op = OPS.with(|o| o.borrow().get(&id).cloned())?;
    Some(f(&op))
}




