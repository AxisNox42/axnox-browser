//! CEF downloads: each one is reported to the app (started / progress / state) and kept for
//! pause, resume and cancel. The engine shows no download UI of its own in a child page.
use crate::events::{push, DlEv, Ev, PageEv};
use cef::*;
use lepton::downloads::State;
use lepton::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub use crate::webview::dialogs::*;

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1) };
    static ASK: Cell<bool> = const { Cell::new(false) };
    static FOLDER: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The engine's download id → ours.
    static IDS: RefCell<HashMap<u32, u64>> = RefCell::new(HashMap::new());
    /// Ours → what pauses / resumes / cancels it.
    static OPS: RefCell<HashMap<u64, DownloadItemCallback>> = RefCell::new(HashMap::new());
    /// Waiting for the save dialog: (where it would go, what lets it start).
    static WAITING: RefCell<HashMap<u64, (String, BeforeDownloadCallback)>> = RefCell::new(HashMap::new());
    /// Last state sent per download (progress events repeat it).
    static LAST: RefCell<HashMap<u64, State>> = RefCell::new(HashMap::new());
}

/// New downloads get ids from here on (after the ones in the saved list).
pub fn set_next_id(n: u64) {
    NEXT.with(|c| c.set(c.get().max(n)));
}

pub fn set_ask(on: bool) {
    ASK.with(|a| a.set(on));
}

/// Where downloads go (None: the Windows Downloads folder).
pub fn set_folder(_any: &Browser, dir: Option<&str>) {
    FOLDER.with(|f| *f.borrow_mut() = dir.map(str::to_string));
}

fn folder() -> String {
    FOLDER.with(|f| f.borrow().clone()).or_else(system_folder).unwrap_or_else(|| ".".into())
}

/// A free file name in `dir` (`name (1).ext` when taken), like the engine would pick.
fn free_path(dir: &str, name: &str) -> String {
    let base = std::path::Path::new(dir);
    let p = base.join(name);
    if !p.exists() {
        return native(&p);
    }
    let stem = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = std::path::Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    native(&(1..1000).map(|i| base.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap_or(p))
}

/// With Windows separators only: the engine fails a download to `C:/dir\name` (settings may
/// keep the folder with `/`).
fn native(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('/', "\\")
}

pub(crate) fn handler(tab: Rc<Cell<TabId>>) -> DownloadHandler {
    Downloads::new(tab)
}

/// The store's own install fetching its file (webstore.js takes that button over, this is for when
/// it could not): the page it is for. Chromium must not finish it: it then looks for a tab in a
/// Chrome window that has none, and crashes.
fn store_install(browser: Option<&mut Browser>, item: &DownloadItem) -> Option<String> {
    let mime = CefString::from(&item.mime_type()).to_string();
    let page = CefString::from(&browser?.main_frame()?.url()).to_string();
    lepton::extensions::is_store_install(&mime, &page).then_some(page)
}

fn state_of(item: &DownloadItem) -> (State, String) {
    if item.is_complete() == 1 {
        (State::Done, String::new())
    } else if item.is_canceled() == 1 {
        (State::Cancelled, String::new())
    } else if item.is_interrupted() == 1 {
        let code = *item.interrupt_reason().as_ref() as i32;
        crate::log::line(&format!("download interrupted: reason {code}"));
        (State::Failed, "받기가 중단됨".into())
    } else if item.is_paused() == 1 {
        (State::Paused, String::new())
    } else {
        (State::Running, String::new())
    }
}

wrap_download_handler! {
    struct Downloads {
        tab: Rc<Cell<TabId>>,
    }

    impl DownloadHandler {
        // the bindings answer "no" for anything not written out: every download would be refused
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> i32 {
            1
        }

        fn on_before_download(&self, browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> i32 {
            let (Some(item), Some(cb)) = (item, callback) else { return 0 };
            if let Some(page) = store_install(browser, item) {
                // left alone it is cancelled, and the store's own install ends there
                push(Ev::Page(self.tab.get(), PageEv::StoreAdd(page)));
                return 1;
            }
            let name = suggested_name.map(|s| s.to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "download".into());
            let path = free_path(&folder(), &name);
            let id = NEXT.with(|c| c.replace(c.get() + 1));
            IDS.with(|m| m.borrow_mut().insert(item.id(), id));
            let url = CefString::from(&item.url()).to_string();
            let total = (item.total_bytes() > 0).then_some(item.total_bytes() as u64);
            push(Ev::Dl(DlEv::Started { id, tab: self.tab.get(), url, path: path.clone(), total }));
            if ASK.with(Cell::get) {
                WAITING.with(|w| w.borrow_mut().insert(id, (path, cb.clone())));
                push(Ev::Dl(DlEv::Ask(id)));
            } else {
                cb.cont(Some(&CefString::from(path.as_str())), 0);
            }
            1
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = item else { return };
            let Some(id) = IDS.with(|m| m.borrow().get(&item.id()).copied()) else { return };
            if let Some(cb) = callback {
                OPS.with(|o| o.borrow_mut().insert(id, cb.clone()));
            }
            let received = item.received_bytes().max(0) as u64;
            let total = (item.total_bytes() > 0).then_some(item.total_bytes() as u64);
            let (state, reason) = state_of(item);
            let changed = LAST.with(|l| l.borrow_mut().insert(id, state) != Some(state));
            if changed || state != State::Running {
                let path = CefString::from(&item.full_path()).to_string();
                push(Ev::Dl(DlEv::State { id, state, reason, path, received, total }));
            } else {
                push(Ev::Dl(DlEv::Progress { id, received, total }));
            }
            if matches!(state, State::Done | State::Cancelled) {
                IDS.with(|m| m.borrow_mut().remove(&item.id()));
            }
        }
    }
}

/// Lets a held download go on to `path`, or cancels it (None). True if it was waiting.
pub fn answer(id: u64, path: Option<&str>) -> bool {
    let Some((_, cb)) = WAITING.with(|w| w.borrow_mut().remove(&id)) else { return false };
    match path {
        // not continuing cancels it
        Some(p) => cb.cont(Some(&CefString::from(p)), 0),
        None => forget(id),
    }
    true
}

pub fn pause(id: u64) {
    if let Some(cb) = OPS.with(|o| o.borrow().get(&id).cloned()) {
        cb.pause();
    }
}

/// Resumes a paused download. False when the engine can't (start over).
pub fn resume(id: u64) -> bool {
    match OPS.with(|o| o.borrow().get(&id).cloned()) {
        Some(cb) => {
            cb.resume();
            true
        }
        None => false,
    }
}

pub fn cancel(id: u64) {
    answer(id, None);
    if let Some(cb) = OPS.with(|o| o.borrow().get(&id).cloned()) {
        cb.cancel();
    }
}

/// Drops the operation (finished and no longer resumable, or removed from the list).
pub fn forget(id: u64) {
    OPS.with(|o| o.borrow_mut().remove(&id));
    LAST.with(|l| l.borrow_mut().remove(&id));
}
