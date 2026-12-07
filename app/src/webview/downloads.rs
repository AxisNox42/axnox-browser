//! WebView2 downloads: hides the engine's own download popup and reports each download
//! to the app (started / progress / state), keeps the operations for pause, resume and
//! cancel, and the Windows dialogs for picking where files go.
use crate::events::{push, DlEv, Ev};
use axnox_browser::downloads::State;
use axnox_browser::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, FOLDERID_Downloads, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
    SHGetKnownFolderPath, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// Whether to ask where to save each download (from the settings).
    static ASK: Cell<bool> = const { Cell::new(false) };
    static OPS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
    /// Downloads waiting for the save dialog: their start event is held with a deferral.
    static WAITING: RefCell<HashMap<u64, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral)>> = RefCell::new(HashMap::new());
}

/// New downloads get ids from here on (after the ones in the saved list).
pub fn set_next_id(n: u64) {
    NEXT.with(|c| c.set(c.get().max(n)));
}

pub fn set_ask(on: bool) {
    ASK.with(|a| a.set(on));
}

fn take(p: PWSTR) -> String {
    CoTaskMemPWSTR::from(p).to_string()
}

/// The Windows Downloads folder.
pub fn system_folder() -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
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

/// Listens for downloads started by this page.
pub unsafe fn hook(wv: &ICoreWebView2, tab: TabId) -> windows::core::Result<()> {
    let Ok(wv4) = wv.cast::<ICoreWebView2_4>() else { return Ok(()) };
    let mut token = Default::default();
    wv4.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // our panel shows it: no engine popup
            args.SetHandled(true)?;
            let op = args.DownloadOperation()?;
            // The engine retries a dropped download by itself and announces the same
            // operation again: it keeps its id, events and place in the list.
            if let Some(id) = OPS.with(|o| o.borrow().iter().find(|(_, x)| **x == op).map(|(id, _)| *id)) {
                let (received, total) = bytes(&op);
                let mut p = PWSTR::null();
                args.ResultFilePath(&mut p)?;
                push(Ev::Dl(DlEv::State { id, state: State::Running, reason: String::new(), path: take(p), received, total }));
                return Ok(());
            }
            let id = NEXT.with(|c| c.replace(c.get() + 1));
            let mut p = PWSTR::null();
            op.Uri(&mut p)?;
            let url = take(p);
            let mut p = PWSTR::null();
            args.ResultFilePath(&mut p)?;
            let path = take(p);
            let (_, total) = bytes(&op);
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
                        let (state, reason) = state_of(&op);
                        let mut p = PWSTR::null();
                        let _ = op.ResultFilePath(&mut p);
                        let (received, total) = bytes(&op);
                        push(Ev::Dl(DlEv::State { id, state, reason, path: take(p), received, total }));
                    }
                    Ok(())
                })),
                &mut t,
            )?;
            OPS.with(|o| o.borrow_mut().insert(id, op));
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
    with_op(id, |op| unsafe {
        let mut can = BOOL(0);
        let _ = op.CanResume(&mut can);
        can.as_bool() && op.Resume().is_ok()
    })
    .unwrap_or(false)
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
}

fn with_op<R>(id: u64, f: impl FnOnce(&ICoreWebView2DownloadOperation) -> R) -> Option<R> {
    let op = OPS.with(|o| o.borrow().get(&id).cloned())?;
    Some(f(&op))
}

/// The "save as" dialog, starting at `path`. None if the user closed it.
pub fn ask_save_path(owner: Option<HWND>, path: &str) -> Option<String> {
    let p = std::path::Path::new(path);
    unsafe {
        let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(dlg.GetOptions().unwrap_or_default() | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM);
        let _ = dlg.SetTitle(&HSTRING::from("다른 이름으로 저장"));
        if let Some(name) = p.file_name() {
            let _ = dlg.SetFileName(&HSTRING::from(name));
        }
        if let Some(ext) = p.extension() {
            let _ = dlg.SetDefaultExtension(&HSTRING::from(ext));
        }
        if let Some(dir) = p.parent() {
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None) {
                let _ = dlg.SetFolder(&item);
            }
        }
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let s = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// A folder picker, starting at `start`. None if the user closed it.
pub fn pick_folder(owner: Option<HWND>, start: Option<&str>) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dlg.SetOptions(dlg.GetOptions().unwrap_or_default() | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let _ = dlg.SetTitle(&HSTRING::from("다운로드 저장 위치"));
        if let Some(dir) = start {
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None) {
                let _ = dlg.SetFolder(&item);
            }
        }
        dlg.Show(owner).ok()?;
        let item = dlg.GetResult().ok()?;
        let s = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out
    }
}

/// Opens Explorer with the file selected.
pub fn show_in_folder(path: &str) {
    use std::os::windows::process::CommandExt;
    let p = std::path::Path::new(path);
    if p.exists() {
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    } else if let Some(dir) = p.parent() {
        crate::platform::open_folder(Some(dir.to_path_buf()));
    }
}
