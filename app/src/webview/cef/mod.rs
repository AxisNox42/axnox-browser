//! CEF pages (`--features cef`): the Chromium engine ships with the app, and every engine
//! process (renderer, GPU, utility) is this same `lutra.exe` started with `--type=…`, so the
//! Task Manager shows Lutra only.
//!
//! CEF runs on the app's own thread ("external message pump"): its callbacks arrive between
//! Slint events, exactly like WebView2's did, so the event queue and the tab code stay as they are.
//! Each page is a child window of ours (hidden until shown), like a WebView2 controller.
mod app;
mod client;
pub mod dark;
pub mod gpu;
mod scheme;

pub use app::{finish, preload_extensions, preload_tracking, set_engine_dir, set_sandbox, subprocess, third_party_blocked, ENGINE_DIR_SWITCH};
pub(crate) use app::loaded_extensions;
pub(crate) use client::devtools_call;
pub(crate) use client::set_dual;
use crate::events::{push, Ev, PageEv};
use crate::pages;
use cef::*;
use lepton::keys::{self, Shortcut};
use lepton::tabs::TabId;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetParent, SetParent, SetWindowPos, ShowWindow, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA,
};

/// Shown in the about window.
pub const ENGINE_NAME: &str = "Chromium (CEF)";
/// The Chromium inside (the store gives files for this version).
pub const ENGINE_VERSION: &str = "158.0.8127.108";
/// Picture-in-picture: put in a page only when PIP starts.
pub const PIP_JS: &str = include_str!("../../inject/pip.js");
/// Marks a tab as having unsaved form input, so it is never frozen or discarded.
pub(crate) const DIRTY_JS: &str = include_str!("../../inject/dirty.js");
/// Light canvas for pages that paint no background (the view's own background is dark).
pub(crate) const CANVAS_JS: &str = include_str!("../../inject/canvas.js");
/// The button on pages of the Chrome Web Store.
pub(crate) const STORE_JS: &str = include_str!("../../inject/webstore.js");
/// For an extension's popup: its size, and which tab is on screen.
const EXT_JS: &str = include_str!("../../inject/extpopup.js");
/// Tells the app when a click wiped the find highlights.
pub(crate) const FIND_JS: &str = include_str!("../../inject/find.js");
/// Tells the app when a page plays sound (CEF reports it only to an audio handler, which would
/// take the sound away from the speakers).
pub(crate) const AUDIO_JS: &str = include_str!("../../inject/audio.js");
/// The page's background before it paints (the view's own background is dark).
/// Left edge of pages kept out of sight.
const ASIDE: i32 = 20000;
const BACKGROUND: u32 = 0xFF12_1315;

pub struct Engine {
    started: bool,
    /// For [`Engine::env`]: there is no environment object, only "the engine is running".
    unit: (),
    /// In-memory context shared by private (incognito) windows; dropped when the last one closes.
    private_ctx: Option<RequestContext>,
}

impl Engine {
    pub fn new(data: PathBuf) -> Engine {
        let started = app::start(&data);
        if !started {
            crate::log::line("cef: initialize failed");
        }
        Engine { started, unit: (), private_ctx: None }
    }

    fn private_context(&mut self) -> Option<RequestContext> {
        if self.private_ctx.is_none() {
            let s = RequestContextSettings::default();
            self.private_ctx = request_context_create_context(Some(&s), None);
        }
        self.private_ctx.clone()
    }

    /// Drops the in-memory private context once the last private window closes.
    pub fn drop_private_context(&mut self) {
        self.private_ctx = None;
    }

    /// True until the first page exists (the profile can be set up then).
    pub fn is_new(&self) -> bool {
        client::live() == 0
    }

    /// Something to hand to `eco::refresh` once the engine runs.
    pub fn env(&self) -> Option<&()> {
        self.started.then_some(&self.unit)
    }
}

/// A page's request for a new window (`window.open`, `target=_blank`). The engine has already
/// made the new page (hidden, connected to the one that asked: `window.opener`, `postMessage`
/// and `close()` work); [`Popup::adopt`] puts it in the tab. Dropped without: closed.
pub struct Popup {
    browser: RefCell<Option<Browser>>,
    tab: Rc<Cell<TabId>>,
    /// Asked for with a size: a real popup (sign-in, payment), not just a link.
    pub sized: bool,
}

impl Popup {
    pub(crate) fn new(browser: Browser, tab: Rc<Cell<TabId>>, sized: bool) -> Popup {
        Popup { browser: RefCell::new(Some(browser)), tab, sized }
    }

    pub fn adopt(&self, p: &Page) -> bool {
        let Some(b) = self.browser.borrow_mut().take() else { return false };
        self.tab.set(p.id);
        p.replace_browser(b, self.tab.clone());
        true
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        if let Some(b) = self.browser.borrow_mut().take() {
            destroy(&b);
        }
    }
}

impl std::fmt::Debug for Popup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Popup(sized: {})", self.sized)
    }
}

/// A right-click in a page. CEF shows Chromium's own menu for now, so none is ever made.
/// A right-click in a page. The engine waits (its own menu is not shown) until this is dropped;
/// [`PageMenu::run`] first picks one of its commands.
pub struct PageMenu {
    pub(super) callback: cef::RunContextMenuCallback,
    pub(super) picked: Cell<Option<i32>>,
    pub target: lepton::ctxmenu::Target,
    pub items: Vec<lepton::ctxmenu::EngineItem>,
    /// Where, physical pixels from the page's top left.
    pub at: (i32, i32),
}

impl PageMenu {
    pub fn run(&self, command: i32) {
        self.picked.set(Some(command));
    }
}

impl Drop for PageMenu {
    fn drop(&mut self) {
        use cef::ImplRunContextMenuCallback;
        match self.picked.get() {
            Some(c) => self.callback.cont(c, cef::EventFlags::default()),
            None => self.callback.cancel(),
        }
    }
}

impl std::fmt::Debug for PageMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PageMenu({:?}, {} items)", self.target.kind, self.items.len())
    }
}

fn key_down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

/// The browser shortcut for a key going down now (modifiers read from the keyboard state).
pub fn shortcut(vk: u32) -> Option<Shortcut> {
    let ctrl = key_down(VK_CONTROL.0);
    let shift = key_down(VK_SHIFT.0);
    let alt = key_down(VK_MENU.0);
    keys::find(vk, keys::Mods { main: ctrl, shift, alt })
}

pub(crate) fn hwnd_of(b: &Browser) -> HWND {
    let h = b.host().map(|h| h.window_handle()).map(|h| h.0 as *mut std::ffi::c_void).unwrap_or(std::ptr::null_mut());
    HWND(h)
}

/// Closes a page without asking it (unload handlers are skipped, as with WebView2). It goes
/// away at once; the engine then asks `DoClose`, which takes its window down. (Destroying the
/// window first makes the engine close the top-level window: the whole app.)
pub(super) fn destroy(b: &Browser) {
    let h = hwnd_of(b);
    crate::gesture::forget_page(h);
    if !h.is_invalid() {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
    match b.host() {
        Some(host) => {
            client::closing(&host);
            host.close_browser(1);
        }
        None if !h.is_invalid() => unsafe {
            let _ = DestroyWindow(h);
        },
        None => {}
    }
}

pub struct Page {
    pub id: TabId,
    /// None until a [`Popup`] puts the engine's page here.
    browser: RefCell<Option<Browser>>,
    tab: RefCell<Rc<Cell<TabId>>>,
    hole_rects: Vec<[i32; 5]>,
    size: (i32, i32),
    /// Last `set_bounds` (an unchanged one is skipped).
    bounds: Option<(i32, i32, i32, i32, i32)>,
    /// Corner radius of the page card, physical pixels.
    radius: i32,
    visible: Cell<bool>,
    /// Kept outside the window's edge: it has not drawn yet. The engine shows a new window by
    /// itself, hidden style or not, and an empty one would cover the page in use.
    aside: Cell<bool>,
}

impl Page {
    /// Creates a page as a child of `parent`, hidden until [`Page::show`]. `url` None: a blank
    /// page (a [`Popup`] then puts the engine's page in its place).
    pub fn create(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: Option<&str>, private: bool) -> std::result::Result<Page, String> {
        Page::build(engine, parent, id, url, None, private)
    }

    /// An extension's popup; `tab`: the address on screen.
    pub fn create_popup(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: &str, tab: &str) -> std::result::Result<Page, String> {
        let js = EXT_JS.replace("__TAB__", &serde_json::Value::from(tab).to_string());
        Page::build(engine, parent, id, Some(url), Some(&js), false)
    }

    fn build(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: Option<&str>, js: Option<&str>, private: bool) -> std::result::Result<Page, String> {
        if !engine.started {
            return Err("웹 엔진(CEF)을 시작하지 못했습니다".into());
        }
        let parent = match parent.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(w)) => HWND(w.hwnd.get() as *mut _),
            _ => return Err("창 핸들이 없습니다".into()),
        };
        let ctx = if private { engine.private_context() } else { None };
        let tab = Rc::new(Cell::new(id));
        // no address: a popup's page comes (made by the engine, see Popup::adopt)
        let b = match url {
            Some(u) => Some(client::create(parent, &pages::to_load(u), tab.clone(), js.is_none(), js, ctx).ok_or("웹 페이지를 만들지 못했습니다")?),
            None => None,
        };
        Ok(Page { id, browser: RefCell::new(b), tab: RefCell::new(tab), hole_rects: vec![], size: (0, 0), bounds: None, radius: 0, visible: Cell::new(false), aside: Cell::new(true) })
    }

    /// Puts the page a [`Popup`] made in place of this one (same window position and holes).
    fn replace_browser(&self, b: Browser, tab: Rc<Cell<TabId>>) {
        crate::log::line("cef: adopt popup");
        let old = self.browser.borrow_mut().replace(b);
        *self.tab.borrow_mut() = tab;
        if let Some(old) = old {
            destroy(&old);
        }
        let h = self.hwnd();
        unsafe {
            if let Some((x, y, w, hh, _)) = self.bounds {
                let _ = SetWindowPos(h, None, self.left(x), y, w.max(1), hh.max(1), SWP_NOZORDER | SWP_NOACTIVATE);
            }
            let _ = ShowWindow(h, if self.visible.get() { SW_SHOWNA } else { SW_HIDE });
        }
        self.apply_region();
    }

    fn hwnd(&self) -> HWND {
        self.browser.borrow().as_ref().map(hwnd_of).unwrap_or_default()
    }

    fn host(&self) -> Option<BrowserHost> {
        self.browser.borrow().as_ref()?.host()
    }

    fn with<R>(&self, f: impl FnOnce(&Browser) -> R) -> Option<R> {
        self.browser.borrow().as_ref().map(f)
    }

    pub fn navigate(&self, url: &str) {
        if let Some(f) = self.with(|b| b.main_frame()).flatten() {
            f.load_url(Some(&CefString::from(pages::to_load(url).as_str())));
        }
    }
    pub fn back(&self) {
        self.with(|b| b.go_back());
    }
    pub fn forward(&self) {
        self.with(|b| b.go_forward());
    }
    pub fn reload(&self) {
        self.with(|b| b.reload());
    }
    pub fn stop(&self) {
        self.with(|b| b.stop_load());
    }
    pub fn set_muted(&self, muted: bool) {
        if let Some(h) = self.host() {
            h.set_audio_muted(muted as i32);
        }
    }
    pub fn devtools(&self) {
        if let Some(h) = self.host() {
            let info = WindowInfo { runtime_style: RuntimeStyle::CHROME, ..Default::default() }.set_as_popup(Default::default(), "개발자 도구");
            h.show_dev_tools(Some(&info), None, Some(&BrowserSettings::default()), None);
        }
    }
    pub fn focus(&self) {
        if crate::platform::test_desktop().is_some() {
            return; // focusing activates the window: a test run must not switch the user's desktop
        }
        if let Some(h) = self.host() {
            h.set_focus(1);
        }
    }
    pub fn focus_parent(&self) {
        if crate::platform::test_desktop().is_some() {
            return;
        }
        if let Some(h) = self.host() {
            h.set_focus(0);
        }
        unsafe {
            if let Ok(p) = GetParent(self.hwnd()) {
                let _ = SetFocus(Some(p));
            }
        }
    }
    /// The engine recolors light pages dark, if the setting says so.
    pub fn start_dark(&self) {
        self.with(dark::start);
    }

    pub fn eval(&self, js: &str) {
        if let Some(f) = self.with(|b| b.main_frame()).flatten() {
            f.execute_java_script(Some(&CefString::from(js)), None, 0);
        }
    }

    /// Places the page (physical pixels, relative to the parent window).
    pub fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32) {
        if self.bounds == Some((x, y, w, h, radius)) {
            return;
        }
        self.bounds = Some((x, y, w, h, radius));
        self.radius = radius;
        unsafe {
            let _ = SetWindowPos(self.hwnd(), None, self.left(x), y, w.max(1), h.max(1), SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if let Some(host) = self.host() {
            host.notify_move_or_resize_started();
        }
        self.size = (w, h);
        self.apply_region();
    }

    /// Moves the page into another window (floating window, or back to the main window).
    pub fn reparent(&mut self, hwnd: isize) -> std::result::Result<(), String> {
        self.bounds = None;
        unsafe { SetParent(self.hwnd(), Some(HWND(hwnd as *mut _))) }.map(|_| ()).map_err(|e| format!("페이지를 옮기지 못했습니다: {e}"))
    }

    pub fn show(&self, visible: bool) {
        if visible {
            self.settle();
        }
        self.set_visible(visible);
    }

    /// Where the window goes: out of sight while the page is aside.
    fn left(&self, x: i32) -> i32 {
        if self.aside.get() { ASIDE } else { x }
    }

    fn set_visible(&self, visible: bool) {
        self.visible.set(visible);
        unsafe {
            let _ = ShowWindow(self.hwnd(), if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }

    /// Shows the page outside the window's edge: it draws there, unseen, until [`Page::settle`].
    /// (Under the last page it would still flash: the engine's first frame ignores the order.)
    pub fn show_aside(&self) {
        self.aside.set(true);
        unsafe {
            let _ = SetWindowPos(self.hwnd(), Some(HWND_BOTTOM), ASIDE, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.set_visible(true);
    }

    /// Back to its place, drawn.
    pub fn settle(&self) {
        self.aside.set(false);
        if let Some((x, y, ..)) = self.bounds {
            unsafe {
                let _ = SetWindowPos(self.hwnd(), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// Cuts holes (page coordinates, physical pixels) where the chrome draws over the page.
    pub fn set_holes(&mut self, holes: Vec<[i32; 5]>) {
        if holes != self.hole_rects {
            self.hole_rects = holes;
            self.apply_region();
        }
    }

    fn apply_region(&self) {
        let hwnd = self.hwnd();
        unsafe {
            if self.hole_rects.is_empty() && self.radius <= 0 {
                SetWindowRgn(hwnd, None, true);
                return;
            }
            let (w, h) = self.size;
            let rgn = if self.radius > 0 {
                CreateRoundRectRgn(0, 0, w + 1, h + 1, self.radius * 2, self.radius * 2)
            } else {
                CreateRectRgn(0, 0, w, h)
            };
            for [x, y, w, h, r] in &self.hole_rects {
                let hole = if *r > 0 {
                    CreateRoundRectRgn(*x, *y, x + w + 1, y + h + 1, r * 2, r * 2)
                } else {
                    CreateRectRgn(*x, *y, x + w, y + h)
                };
                CombineRgn(Some(rgn), Some(rgn), Some(hole), RGN_DIFF);
                let _ = DeleteObject(hole.into());
            }
            // The window owns the region from here on.
            SetWindowRgn(hwnd, Some(rgn), true);
        }
    }

    /// Chromium's find bar belongs to its own window frame, which a page in our window does not
    /// have: the browser draws the bar and calls [`Page::find`].
    pub fn own_find(&self) -> bool {
        true
    }

    pub fn open_find(&self) {}

    /// Finds `text` in the page, highlighting every match; `next`: steps on from the one shown
    /// (a new text starts over). Reported as [`PageEv::Found`].
    pub fn find(&self, text: &str, forward: bool, next: bool) {
        if let Some(h) = self.host() {
            if text.is_empty() {
                h.stop_finding(1);
            } else {
                h.find(Some(&CefString::from(text)), forward as i32, 0, next as i32);
            }
        }
    }

    /// Marks the matches again after a click wiped them (the engine ignores the same search
    /// unless the old one is stopped first).
    pub fn refind(&self, text: &str) {
        if let Some(h) = self.host() {
            h.stop_finding(0);
            h.find(Some(&CefString::from(text)), 1, 0, 0);
        }
    }

    pub fn stop_find(&self) {
        if let Some(h) = self.host() {
            h.stop_finding(1);
        }
    }

    /// Page zoom, percent of normal.
    pub fn set_zoom(&self, percent: u32) {
        if let Some(h) = self.host() {
            // Chromium's zoom level: 1.2 to the power of the level
            h.set_zoom_level((percent.clamp(25, 500) as f64 / 100.0).ln() / 1.2f64.ln());
        }
    }

    /// Back / forward state on demand (CEF reports it with an event instead).
    pub fn history(&self) -> Option<(bool, bool)> {
        None
    }

    /// The engine's handle for profile-wide settings (any page will do).
    pub fn webview(&self) -> Browser {
        self.browser.borrow().clone().or_else(client::any).expect("a page exists")
    }

    /// Right-click shows the browser's menu (true) or the engine's own (a floating window is
    /// too small for it and draws no menus).
    pub fn set_own_menu(&self, on: bool) {
        if let Some(b) = self.browser.borrow().as_ref() {
            client::set_own_menu(b.identifier(), on);
            // no gestures in floating windows either
            if on {
                crate::gesture::add_page(hwnd_of(b), self.tab.borrow().clone());
            } else {
                crate::gesture::remove_page(hwnd_of(b));
            }
        }
    }

    /// A PNG of what the page shows now, reported as [`PageEv::Captured`].
    pub fn capture(&self, id: TabId, copy: bool) {
        match self.browser.borrow().as_ref() {
            Some(b) => client::capture(b, id, copy),
            None => push(Ev::Page(id, PageEv::Captured(vec![], copy))),
        }
    }

    /// Sends one DevTools protocol command (lifecycle, memory pressure, cache).
    pub(crate) fn devtools_call(&self, method: &str, params: serde_json::Value) {
        self.with(|b| client::devtools_call(b, method, params));
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if let Some(b) = self.browser.borrow_mut().take() {
            destroy(&b);
        }
    }
}

/// The renderer process of a page, once it has said hello.
pub(crate) fn renderer_pid_of(b: &Browser) -> Option<u32> {
    client::renderer_pid(b)
}

/// Every renderer process that draws a page now.
pub(crate) fn renderer_pids() -> Vec<u32> {
    client::all_pids()
}

/// For `PageEv`s from a page: the tab it is in now.
pub(crate) fn send(tab: &Rc<Cell<TabId>>, ev: PageEv) {
    push(Ev::Page(tab.get(), ev));
}
