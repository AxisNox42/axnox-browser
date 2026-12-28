//! One CEF client per page: page events → the app's queue, popups, messages from the page.
use super::{hwnd_of, send, shortcut, Popup};
use crate::events::{push, Ev, PageEv, PipMsg};
use crate::pages;
use cef::*;
use lepton::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetParent, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_TABSTOP};

thread_local! {
    static LIVE: Cell<usize> = const { Cell::new(0) };
    /// Pages the app is closing itself (so `DoClose` is not the page's `window.close()`).
    static CLOSING: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
    /// The renderer process of each page, by browser id (the renderer says hello).
    static PIDS: RefCell<HashMap<i32, u32>> = RefCell::new(HashMap::new());
    /// Every page the engine has, to close what is left when the app quits.
    static ALL: RefCell<HashMap<i32, Browser>> = RefCell::new(HashMap::new());
    /// Dual tab: tabs whose links open in the other pane. `true`: also those that the page's own
    /// scripts follow.
    static DUAL: RefCell<HashMap<TabId, bool>> = RefCell::new(HashMap::new());
    /// Pages whose right-click shows the engine's menu (floating windows), by browser id.
    static NO_MENU: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
}

/// Right-click shows the browser's menu (`on`) or the engine's own, for one page.
pub(super) fn set_own_menu(id: i32, on: bool) {
    NO_MENU.with(|m| {
        let mut m = m.borrow_mut();
        if on {
            m.remove(&id);
        } else {
            m.insert(id);
        }
    });
}

/// Dual tab: whether links of `tab` go to the other pane (None: no).
pub fn set_dual(tab: TabId, on: Option<bool>) {
    DUAL.with(|d| match on {
        Some(scripts) => d.borrow_mut().insert(tab, scripts),
        None => d.borrow_mut().remove(&tab),
    });
}

/// Any page the engine has (for profile-wide settings).
pub(super) fn any() -> Option<Browser> {
    ALL.with(|a| a.borrow().values().next().cloned())
}

/// Closes every page still open (the app is quitting).
pub(super) fn close_all() {
    let all: Vec<Browser> = ALL.with(|a| a.borrow().values().cloned().collect());
    for b in all {
        super::destroy(&b);
    }
}

/// Pages the engine still has (closing ones included).
pub(crate) fn live() -> usize {
    LIVE.with(Cell::get)
}

pub(super) fn closing(host: &BrowserHost) {
    if let Some(b) = host.browser() {
        CLOSING.with(|c| c.borrow_mut().insert(b.identifier()));
    }
}

pub(super) fn renderer_pid(b: &Browser) -> Option<u32> {
    PIDS.with(|p| p.borrow().get(&b.identifier()).copied())
}

/// Pages that are open and stay open.
pub(super) fn open_pages() -> Vec<Browser> {
    CLOSING.with(|c| {
        let closing = c.borrow();
        ALL.with(|a| a.borrow().iter().filter(|(id, _)| !closing.contains(id)).map(|(_, b)| b.clone()).collect())
    })
}

/// Every renderer process that draws a page now.
pub(crate) fn all_pids() -> Vec<u32> {
    let mut v: Vec<u32> = PIDS.with(|p| p.borrow().values().copied().collect());
    v.sort_unstable();
    v.dedup();
    v
}

fn child_info(parent: HWND) -> WindowInfo {
    let mut info = WindowInfo { runtime_style: RuntimeStyle::CHROME, ..Default::default() }
        .set_as_child(sys::HWND(parent.0 as *mut sys::HWND__), &Rect { x: 0, y: 0, width: 1, height: 1 });
    // hidden until the app shows it
    info.style = (WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_TABSTOP).0;
    info
}

fn settings() -> BrowserSettings {
    BrowserSettings { background_color: super::BACKGROUND, ..Default::default() }
}

/// A new page under `parent`. `own_menu`: an ordinary tab (not an extension's popup).
pub(super) fn create(parent: HWND, url: &str, tab: Rc<Cell<TabId>>, own_menu: bool, js: Option<&str>, mut ctx: Option<RequestContext>) -> Option<Browser> {
    let info = child_info(parent);
    let mut client = PageClient::new(tab, None, own_menu);
    let mut extra = js.and_then(|js| {
        let d = dictionary_value_create()?;
        d.set_string(Some(&CefString::from("ext")), Some(&CefString::from(js)));
        Some(d)
    });
    browser_host_create_browser_sync(Some(&info), Some(&mut client), Some(&CefString::from(url)), Some(&settings()), extra.as_mut(), ctx.as_mut())
}

/// A popup the engine made for `opener`: its window was given, the page waits for a tab.
#[derive(Clone)]
struct Opener {
    tab: TabId,
    url: String,
    sized: bool,
}

thread_local! {
    static DEVTOOLS_ID: Cell<i32> = const { Cell::new(1) };
    /// Captures waiting for the engine's answer, by DevTools message id: the tab, whether it
    /// is for the clipboard, and what keeps the answer coming.
    static SHOTS: RefCell<HashMap<i32, (TabId, bool, Registration)>> = RefCell::new(HashMap::new());
    /// Observers that answered, let go of outside their own call.
    static DONE: RefCell<Vec<Registration>> = const { RefCell::new(Vec::new()) };
}

fn devtools_send(b: &Browser, method: &str, params: serde_json::Value) -> Option<i32> {
    let id = DEVTOOLS_ID.with(|c| c.replace(c.get() + 1));
    let msg = serde_json::json!({ "id": id, "method": method, "params": params }).to_string();
    let h = b.host()?;
    (h.send_dev_tools_message(Some(msg.as_bytes())) != 0).then_some(id)
}

pub(crate) fn devtools_call(b: &Browser, method: &str, params: serde_json::Value) {
    devtools_send(b, method, params);
}

/// Screen capture of a page: DevTools `Page.captureScreenshot`, answered to [`Shots`].
pub(super) fn capture(b: &Browser, id: TabId, copy: bool) {
    DONE.with(|d| d.borrow_mut().clear());
    let fail = || push(Ev::Page(id, PageEv::Captured(vec![], copy)));
    let Some(h) = b.host() else { return fail() };
    let Some(reg) = h.add_dev_tools_message_observer(Some(&mut Shots::new())) else { return fail() };
    match devtools_send(b, "Page.captureScreenshot", serde_json::json!({ "format": "png" })) {
        Some(msg) => {
            SHOTS.with(|s| s.borrow_mut().insert(msg, (id, copy, reg)));
        }
        None => fail(),
    }
}

wrap_dev_tools_message_observer! {
    struct Shots;

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, _browser: Option<&mut Browser>, message_id: i32, success: i32, result: Option<&[u8]>) {
            let Some((tab, copy, reg)) = SHOTS.with(|s| s.borrow_mut().remove(&message_id)) else { return };
            DONE.with(|d| d.borrow_mut().push(reg));
            let png = (success != 0)
                .then_some(result)
                .flatten()
                .and_then(|r| serde_json::from_slice::<serde_json::Value>(r).ok())
                .and_then(|v| lepton::extensions::unbase64(v.get("data")?.as_str()?))
                .unwrap_or_default();
            push(Ev::Page(tab, PageEv::Captured(png, copy)));
        }
    }
}

wrap_find_handler! {
    struct Finder {
        tab: Rc<Cell<TabId>>,
    }

    impl FindHandler {
        fn on_find_result(&self, _browser: Option<&mut Browser>, _identifier: i32, count: i32, _selection_rect: Option<&Rect>, active_match_ordinal: i32, _final_update: i32) {
            push(Ev::Page(self.tab.get(), PageEv::Found(active_match_ordinal.max(0), count.max(0))));
        }
    }
}

wrap_client! {
    struct PageClient {
        tab: Rc<Cell<TabId>>,
        opener: Option<Opener>,
        own_menu: bool,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Display::new(self.tab.clone()))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Load::new(self.tab.clone()))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(LifeSpan::new(self.tab.clone(), self.opener.clone(), self.own_menu))
        }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(Keys::new(self.tab.clone()))
        }
        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(Focus::new(self.tab.clone()))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(crate::webview::downloads::handler(self.tab.clone()))
        }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(Menus::new(self.tab.clone(), self.own_menu))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(Requests::new(self.tab.clone()))
        }
        fn find_handler(&self) -> Option<FindHandler> {
            Some(Finder::new(self.tab.clone()))
        }

        fn on_process_message_received(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source_process: ProcessId, message: Option<&mut ProcessMessage>) -> i32 {
            let Some(m) = message else { return 0 };
            let name = CefString::from(&m.name()).to_string();
            let Some(args) = m.argument_list() else { return 0 };
            match name.as_str() {
                "pid" => {
                    if let Some(b) = browser {
                        PIDS.with(|p| p.borrow_mut().insert(b.identifier(), args.int(0) as u32));
                    }
                }
                "ipc" => {
                    let body = CefString::from(&args.string(0)).to_string();
                    if let (Some(d), Some(b), Some(f)) = (body.strip_prefix("drawn:"), browser, frame.as_ref()) {
                        super::gpu::answer(b.identifier(), &CefString::from(&f.identifier()).to_string(), d);
                        return 1;
                    }
                    let from = frame.map(|f| CefString::from(&f.url()).to_string()).unwrap_or_else(|| CefString::from(&args.string(1)).to_string());
                    ipc(&self.tab, &from, body, self.own_menu);
                }
                _ => return 0,
            }
            1
        }
    }
}

/// What a page sent with `window.ipc.postMessage` (the same rules as with WebView2).
fn ipc(tab: &Rc<Cell<TabId>>, from: &str, body: String, ordinary: bool) {
    let id = tab.get();
    let from_internal = from.starts_with(pages::ORIGIN);
    if let Some(v) = body.strip_prefix("audible:") {
        send(tab, PageEv::Audible(v == "1"));
    } else if let Some(n) = body.strip_prefix("painted:") {
        send(tab, PageEv::Painted(n.parse().unwrap_or(0)));
    } else if body.starts_with("dirty:") {
        send(tab, PageEv::FormDirty(body == "dirty:1"));
    } else if let Some(y) = body.strip_prefix("scroll:").and_then(|y| y.parse().ok()) {
        send(tab, PageEv::Scrolled(y));
    } else if let Some(cmd) = body.strip_prefix("pip:") {
        if let Some(m) = PipMsg::parse(cmd) {
            send(tab, PageEv::Pip(m));
        }
    } else if let Some(url) = body.strip_prefix("dual:").filter(|u| ordinary && lepton::duallink::is_web(u) && DUAL.with(|d| d.borrow().contains_key(&id))) {
        send(tab, PageEv::DualLink(url.into()));
    } else if body == "find:press" {
        send(tab, PageEv::FindPress);
    } else if let Some(m) = body.strip_prefix("ext:").filter(|_| !ordinary && id == crate::browser::extensions::POPUP) {
        send(tab, PageEv::ExtPopup(m.into()));
    } else if body == "store:add" && from.starts_with(lepton::extensions::STORE) {
        send(tab, PageEv::StoreAdd(from.to_string()));
    } else if from_internal {
        send(tab, PageEv::Ipc(body));
    }
}

wrap_display_handler! {
    struct Display {
        tab: Rc<Cell<TabId>>,
    }

    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() == 1) {
                let u = url.map(|u| u.to_string()).unwrap_or_default();
                let u = pages::to_display(&u);
                if let Some(b) = browser {
                    crate::gesture::page_at(hwnd_of(b), &u);
                }
                send(&self.tab, PageEv::Url(u));
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            send(&self.tab, PageEv::Title(title.map(|t| t.to_string()).unwrap_or_default()));
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            // a borrowed list: the clone doesn't own (or free) it
            let first = icon_urls.and_then(|l| l.clone().into_iter().next());
            let (Some(b), Some(url)) = (browser, first) else {
                send(&self.tab, PageEv::Favicon(vec![]));
                return;
            };
            if let Some(h) = b.host() {
                let mut done = Icon::new(self.tab.clone());
                h.download_image(Some(&CefString::from(url.as_str())), 1, 64, 0, Some(&mut done));
            }
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            send(&self.tab, PageEv::FullScreen(fullscreen == 1));
        }
    }
}

wrap_download_image_callback! {
    struct Icon {
        tab: Rc<Cell<TabId>>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: i32, image: Option<&mut Image>) {
            let png = image
                .and_then(|i| {
                    let (mut w, mut h) = (0, 0);
                    i.as_png(1.0, 1, Some(&mut w), Some(&mut h))
                })
                .map(|bin| {
                    let mut buf = vec![0u8; bin.size()];
                    let got = bin.data(Some(&mut buf), 0);
                    buf.truncate(got);
                    buf
                })
                .unwrap_or_default();
            send(&self.tab, PageEv::Favicon(png));
        }
    }
}

wrap_load_handler! {
    struct Load {
        tab: Rc<Cell<TabId>>,
    }

    impl LoadHandler {
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            if let (Some(b), Some(f)) = (browser, frame) {
                super::dark::loaded(b, f);
            }
        }

        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, is_loading: i32, can_go_back: i32, can_go_forward: i32) {
            send(&self.tab, PageEv::Loading(is_loading == 1));
            send(&self.tab, PageEv::History { back: can_go_back == 1, forward: can_go_forward == 1 });
        }
    }
}

wrap_keyboard_handler! {
    struct Keys {
        tab: Rc<Cell<TabId>>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(&self, _browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut sys::MSG>, _is_keyboard_shortcut: Option<&mut i32>) -> i32 {
            let Some(e) = event else { return 0 };
            if e.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            // find in page: the engine has no bar here, the browser draws one
            let (ctrl, shift, alt) = (e.modifiers & (1 << 2) != 0, e.modifiers & (1 << 1) != 0, e.modifiers & (1 << 3) != 0);
            if e.windows_key_code == 0x46 && ctrl && !shift && !alt {
                push(Ev::Menu(lepton::menus::Cmd::Find));
                return 1;
            }
            if e.windows_key_code == 0x72 && !ctrl && !alt {
                push(Ev::FindStep(!shift));
                return 1;
            }
            match shortcut(e.windows_key_code as u32) {
                Some(s) => {
                    push(Ev::Key(self.tab.get(), s));
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_focus_handler! {
    struct Focus {
        tab: Rc<Cell<TabId>>,
    }

    impl FocusHandler {
        // a test run on another desktop: the engine must never take the focus itself (it would
        // activate the window and Windows would switch the user's screen to that desktop)
        fn on_set_focus(&self, _browser: Option<&mut Browser>, _source: FocusSource) -> ::std::os::raw::c_int {
            crate::platform::test_desktop().is_some() as _
        }
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            send(&self.tab, PageEv::Focused);
        }
    }
}

wrap_request_handler! {
    struct Requests {
        tab: Rc<Cell<TabId>>,
    }

    impl RequestHandler {
        /// Dual tab: a link the page's script follows (no `<a>` to catch) goes to the other pane.
        fn on_before_browse(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: i32, is_redirect: i32) -> i32 {
            if !DUAL.with(|d| d.borrow().get(&self.tab.get()).copied().unwrap_or(false)) {
                return 0;
            }
            let (Some(f), Some(r)) = (frame, request) else { return 0 };
            let url = CefString::from(&r.url()).to_string();
            let method = CefString::from(&r.method()).to_string();
            let nav = lepton::duallink::Nav {
                url: &url,
                method: &method,
                transition: r.transition_type().get_raw(),
                main_frame: f.is_main() == 1,
                gesture: user_gesture == 1,
                redirect: is_redirect == 1,
            };
            if !lepton::duallink::follows_link(&nav) {
                return 0;
            }
            send(&self.tab, PageEv::DualLink(url));
            1
        }

        /// Ctrl+click, middle click, Shift+click on a link. Left alone, Chromium opens a browser
        /// window of its own for it (which we close): the app opens the tab instead.
        fn on_open_urlfrom_tab(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, target_url: Option<&CefString>, target_disposition: WindowOpenDisposition, user_gesture: i32) -> i32 {
            let how = target_disposition.get_raw();
            let front = match how {
                4 => false,            // NEW_BACKGROUND_TAB
                3 | 5 | 6 | 8 => true, // NEW_FOREGROUND_TAB, NEW_POPUP, NEW_WINDOW, OFF_THE_RECORD
                _ => return 0,
            };
            let url = target_url.map(|u| u.to_string()).unwrap_or_default();
            // a script faking the click must not fill the tab list
            if user_gesture != 1 || url.is_empty() {
                crate::log::line(&format!("cef: link to a new tab refused ({how}, gesture {user_gesture})"));
                return 1;
            }
            send(&self.tab, PageEv::OpenLink(pages::to_display(&url), front));
            1
        }
    }
}

wrap_life_span_handler! {
    struct LifeSpan {
        tab: Rc<Cell<TabId>>,
        opener: Option<Opener>,
        own_menu: bool,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: i32,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: i32,
            popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            settings_out: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            // the new page is made hidden in our window, connected to this one (window.opener);
            // the app puts it in a tab when it is there (on_after_created)
            let Some(b) = browser else { return 1 };
            crate::log::line("cef: popup asked");
            let parent = unsafe { GetParent(hwnd_of(b)) }.unwrap_or_default();
            let url = target_url.map(|u| u.to_string()).unwrap_or_default();
            let sized = popup_features.is_some_and(|f| f.width_set == 1 || f.height_set == 1);
            if let Some(w) = window_info {
                *w = child_info(parent);
            }
            if let Some(s) = settings_out {
                s.background_color = super::BACKGROUND;
            }
            if let Some(c) = client {
                let opener = Opener { tab: self.tab.get(), url, sized };
                *c = Some(PageClient::new(Rc::new(Cell::new(0)), Some(opener), true));
            }
            0
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            LIVE.with(|l| l.set(l.get() + 1));
            if let Some(b) = browser.as_deref() {
                ALL.with(|a| a.borrow_mut().insert(b.identifier(), b.clone()));
                if self.own_menu {
                    crate::gesture::add_page(hwnd_of(b), self.tab.clone());
                }
            }
            if let (Some(o), Some(b)) = (&self.opener, browser) {
                crate::log::line("cef: popup made");
                let popup = Popup::new(b.clone(), self.tab.clone(), o.sized);
                push(Ev::Page(o.tab, PageEv::NewWindow(pages::to_display(&o.url), Some(Rc::new(popup)))));
            }
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            // a child page: CEF would otherwise send WM_CLOSE to our main window
            let browser_ref = browser.as_deref();
            let id = browser_ref.map(|b| b.identifier()).unwrap_or(-1);
            crate::log::line(&format!("cef: do_close {id}"));
            if CLOSING.with(|c| c.borrow().contains(&id)) {
                // the app closes it: take the window down here (returning 0 would make the
                // engine close our main window)
                if let Some(b) = browser_ref {
                    let h = hwnd_of(b);
                    if !h.is_invalid() {
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(h);
                        }
                    }
                }
            } else {
                // the page called window.close(): the app closes the tab (and the page with it)
                send(&self.tab, PageEv::CloseWindow);
            }
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            LIVE.with(|l| l.set(l.get().saturating_sub(1)));
            if let Some(b) = browser {
                let id = b.identifier();
                // gone without the app asking (window.close() can skip DoClose): close its tab
                if !CLOSING.with(|c| c.borrow_mut().remove(&id)) {
                    crate::log::line(&format!("cef: page {id} closed itself"));
                    send(&self.tab, PageEv::CloseWindow);
                }
                PIDS.with(|p| p.borrow_mut().remove(&id));
                ALL.with(|a| a.borrow_mut().remove(&id));
            }
        }
    }
}

wrap_context_menu_handler! {
    struct Menus {
        tab: Rc<Cell<TabId>>,
        own_menu: bool,
    }

    impl ContextMenuHandler {
        // our own right-click menu instead of Chromium's (the engine waits for the pick)
        fn run_context_menu(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> i32 {
            let (Some(b), Some(p), Some(m), Some(cb)) = (browser, params, model, callback) else { return 0 };
            if !self.own_menu || NO_MENU.with(|n| n.borrow().contains(&b.identifier())) {
                return 0;
            }
            let mut items = vec![];
            menu_items(m, "", &mut items);
            let target = menu_target(p);
            let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd_of(b)) }.max(96) as f64 / 96.0;
            let at = ((p.xcoord() as f64 * scale).round() as i32, (p.ycoord() as f64 * scale).round() as i32);
            crate::log::line(&format!(
                "menu {:?} edit={} link={} sel={} items={}",
                target.kind,
                target.editable,
                target.link.is_some(),
                target.selection.is_some(),
                items.iter().map(|i| format!("{}:{}={}{}", i.id, i.name, i.label, if i.enabled { "" } else { "(off)" })).collect::<Vec<_>>().join(",")
            ));
            let menu = super::PageMenu { callback: cb.clone(), picked: Cell::new(None), target, items, at };
            send(&self.tab, PageEv::Menu(Rc::new(menu)));
            1
        }
    }
}

/// The engine's rows, submenus flattened (`Parent › child`), separators dropped.
fn menu_items(m: &MenuModel, prefix: &str, out: &mut Vec<lepton::ctxmenu::EngineItem>) {
    for i in 0..m.count() {
        let kind = m.type_at(i);
        let label = CefString::from(&m.label_at(i)).to_string();
        let label = if prefix.is_empty() { label } else { format!("{prefix} › {label}") };
        if kind == MenuItemType::SEPARATOR || m.is_visible_at(i) == 0 {
            continue;
        }
        if kind == MenuItemType::SUBMENU {
            if let Some(sub) = m.sub_menu_at(i) {
                menu_items(&sub, &label.replace('&', ""), out);
            }
            continue;
        }
        let id = m.command_id_at(i);
        let check = kind == MenuItemType::CHECK || kind == MenuItemType::RADIO;
        out.push(lepton::ctxmenu::EngineItem {
            id,
            name: command_name(id).into(),
            label,
            enabled: m.is_enabled_at(i) == 1,
            checked: check.then_some(m.is_checked_at(i) == 1),
        });
    }
}

/// The WebView2 name of an engine command (the menu rules in `lepton::ctxmenu` go by these).
/// CEF's own ids (cef_menu_id_t) and Chromium's (chrome/app/chrome_command_ids.h).
fn command_name(id: i32) -> &'static str {
    match id {
        100 | 33000 => "back",
        101 | 33001 => "forward",
        102 | 33002 => "reload",
        110 | 50154 => "undo",
        111 | 50155 => "redo",
        112 | 50151 => "cut",
        113 | 50150 => "copy",
        114 | 50152 => "paste",
        50157 => "pasteAndMatchStyle",
        116 | 50156 => "selectAll",
        131 | 35003 => "print",
        132 | 35002 => "viewPageSource",
        35004 => "saveAs",
        50100 => "openLinkInNewTab",
        50101 => "openLinkInNewWindow",
        50102 => "openLinkInIncognitoWindow",
        50103 => "saveLinkAs",
        50104 => "copyLinkLocation",
        50120 => "saveImageAs",
        50121 => "copyImageLocation",
        50122 => "copyImage",
        50123 => "openImageInNewTab",
        50127 => "searchImageWithLens",
        50130 => "saveVideoFrameAs",
        50131 => "saveMediaAs",
        50132 => "copyMediaLocation",
        50133 => "copyVideoFrame",
        50134 => "searchImageWithLens",
        50136 => "openMediaInNewTab",
        50137 => "pictureInPicture",
        50140 => "loop",
        50141 => "showAllControls",
        50158 => "copyLinkToHighlight",
        50162 => "inspectElement",
        50191 => "searchWebFor",
        51034 => "createQrCode",
        52999 => "importPasswords",
        // spelling: the suggestions (41000..) stay, the language options go
        41005..=41200 | 50164 | 50168 => "spellCheckOptions",
        _ => "other",
    }
}

fn menu_target(p: &ContextMenuParams) -> lepton::ctxmenu::Target {
    use lepton::ctxmenu::{Kind, Target};
    let text = |s: CefStringUserfree| Some(CefString::from(&s).to_string()).filter(|s| !s.is_empty());
    let page = pages::to_display(&text(p.page_url()).unwrap_or_default());
    let selection = text(p.selection_text());
    let media = p.media_type();
    Target {
        kind: if media == ContextMenuMediaType::IMAGE {
            Kind::Image
        } else if media == ContextMenuMediaType::VIDEO {
            Kind::Video
        } else if media == ContextMenuMediaType::AUDIO {
            Kind::Audio
        } else if selection.is_some() {
            Kind::Selection
        } else {
            Kind::Page
        },
        editable: p.is_editable() == 1,
        link: text(p.link_url()).map(|u| pages::to_display(&u)),
        src: text(p.source_url()),
        selection,
        internal: pages::is_internal(&page),
        gestures_off: None,
        dark_off: None,
        dual: false,
        page,
    }
}
