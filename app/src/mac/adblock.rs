//! Ad and tracker blocking on macOS: WKWebView has no extensions, so the rules come as a
//! WebKit content-blocker list (`<app>/Contents/Resources/adblock/rules.json`, made from the
//! bundled uBlock Origin Lite rulesets by `tools/ubol-to-wk.py` at build time). WebKit compiles
//! the list once (kept in its store between runs) and blocks inside the engine.
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_foundation::NSString;
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use wry::WebViewExtMacOS;

thread_local! {
    static LIST: RefCell<Option<Retained<WKContentRuleList>>> = const { RefCell::new(None) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    static ON: Cell<bool> = const { Cell::new(false) };
    /// Pages created before the list was ready.
    static WAITING: RefCell<Vec<Retained<WKUserContentController>>> = const { RefCell::new(Vec::new()) };
}

/// `AxNox Browser.app/Contents/Resources/adblock` (next to `MacOS/`).
pub fn bundled_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.parent()?.join("Resources").join("adblock");
    dir.join("rules.json").is_file().then_some(dir)
}

fn attach(mgr: &WKUserContentController, list: &WKContentRuleList) {
    unsafe {
        mgr.removeContentRuleList(list);
        mgr.addContentRuleList(list);
    }
}

fn ready(list: Retained<WKContentRuleList>) {
    LOADING.with(|l| l.set(false));
    let waiting = WAITING.with(|w| std::mem::take(&mut *w.borrow_mut()));
    if ON.with(Cell::get) {
        for m in &waiting {
            attach(m, &list);
        }
    }
    LIST.with(|l| *l.borrow_mut() = Some(list));
}

/// Looks the compiled list up in WebKit's store; compiles `rules.json` when it is not there.
fn load(dir: &Path) {
    let file = dir.join("rules.json");
    let Ok(md) = std::fs::metadata(&file) else { return };
    let stamp = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let id = NSString::from_str(&format!("axnox-adblock-{}-{stamp}", md.len()));
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else { return };
    LOADING.with(|l| l.set(true));
    let store2 = store.clone();
    let id2 = id.clone();
    let looked = RcBlock::new(move |list: *mut WKContentRuleList, _err: *mut objc2_foundation::NSError| {
        if let Some(list) = unsafe { Retained::retain(list) } {
            ready(list);
            return;
        }
        let Ok(json) = std::fs::read_to_string(&file) else {
            LOADING.with(|l| l.set(false));
            return;
        };
        let compiled = RcBlock::new(|list: *mut WKContentRuleList, _err: *mut objc2_foundation::NSError| match unsafe { Retained::retain(list) } {
            Some(list) => ready(list),
            None => {
                LOADING.with(|l| l.set(false));
                crate::log::line("adblock: WebKit could not compile the rules");
            }
        });
        unsafe {
            store2.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&id2),
                Some(&NSString::from_str(&json)),
                Some(&compiled),
            );
        }
    });
    unsafe { store.lookUpContentRuleListForIdentifier_completionHandler(Some(&id), Some(&looked)) };
}

/// Makes the page match the setting.
pub fn sync(wv: &wry::WebView, dir: Option<&Path>, on: bool) {
    ON.with(|o| o.set(on));
    let mgr = wv.manager();
    let list = LIST.with(|l| l.borrow().clone());
    match (on, list) {
        (false, Some(list)) => unsafe { mgr.removeContentRuleList(&list) },
        (false, None) => {}
        (true, Some(list)) => attach(&mgr, &list),
        (true, None) => {
            WAITING.with(|w| w.borrow_mut().push(mgr));
            if let Some(dir) = dir.filter(|_| !LOADING.with(Cell::get)) {
                load(dir);
            }
        }
    }
}
