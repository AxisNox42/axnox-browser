//! WebView2 pages via wry, plus the WebView2-only parts wry doesn't expose
//! (source/history/fullscreen/audio events, accelerator keys, suspend, window regions).
use crate::events::{push, Ev, PageEv, PipMsg};
use lepton::keys::{self, Shortcut};
use crate::pages;
use lepton::tabs::TabId;
use raw_window_handle::HasWindowHandle;
use std::path::PathBuf;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, PWSTR};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// Engine start options (the same for every page: they belong to the shared environment).
/// - wry's defaults: no mini menu / PDF toolbar popups, SmartScreen off.
/// - Off: translate offers, Google/Microsoft "optimization hints" downloads, casting, feed
///   suggestions, autofill server calls, background networking and component updates.
/// - One renderer per site instead of per tab group: tabs of the same site share memory.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,msEdgeTranslate,OptimizationHints,OptimizationGuideModelDownloading,MediaRouter,DialMediaRouteProvider,InterestFeedContentSuggestions,AutofillServerCommunication --disable-background-networking --disable-component-update --process-per-site";

/// Marks a tab as having unsaved form input, so it is never frozen or discarded.
const DIRTY_JS: &str = include_str!("../inject/dirty.js");
/// Light canvas for pages that paint no background (the view's own background is dark).
const CANVAS_JS: &str = include_str!("../inject/canvas.js");
/// For an extension's popup: its size, and which tab is on screen.
const EXT_JS: &str = include_str!("../inject/extpopup.js");
/// The button on pages of the Chrome Web Store.
const STORE_JS: &str = include_str!("../inject/webstore.js");
/// Shown in the about window.
pub const ENGINE_NAME: &str = "Microsoft Edge WebView2";
/// Picture-in-picture: put in a page only when PIP starts.
pub const PIP_JS: &str = include_str!("../inject/pip.js");

pub struct Engine {
    context: WebContext,
    env: Option<ICoreWebView2Environment>,
}

impl Engine {
    pub fn env(&self) -> Option<&ICoreWebView2Environment> {
        self.env.as_ref()
    }

    pub fn new(data: PathBuf) -> Engine {
        Engine { context: WebContext::new(Some(data)), env: None }
    }

    /// True until the first page exists (the profile can be set up then).
    pub fn is_new(&self) -> bool {
        self.env.is_none()
    }

    pub fn drop_private_context(&mut self) {}
}

/// A page's request for a new window (`window.open`, `target=_blank`). The engine waits until
/// the new page is handed over, so the two stay connected: `window.open` returns the window,
/// `window.opener` / `postMessage` / `close()` work. Sign-in popups depend on it.
/// Dropped without [`Popup::adopt`]: the request is refused.
pub struct Popup {
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    /// Asked for with a size: a real popup (sign-in, payment), not just a link.
    pub sized: bool,
}

impl Popup {
    pub fn adopt(&self, p: &Page) -> bool {
        match unsafe { self.args.SetNewWindow(&p.webview()) } {
            Ok(()) => true,
            Err(e) => {
                crate::log::line(&format!("new window: {e}"));
                false
            }
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = self.args.SetHandled(true);
            let _ = self.deferral.Complete();
        }
    }
}

impl std::fmt::Debug for Popup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Popup(sized: {})", self.sized)
    }
}

/// A right-click in a page. The engine waits (its own menu is not shown) until this is dropped;
/// [`PageMenu::run`] first makes it run one of its commands.
pub struct PageMenu {
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    pub target: lepton::ctxmenu::Target,
    pub items: Vec<lepton::ctxmenu::EngineItem>,
    /// Where, physical pixels from the page's top left.
    pub at: (i32, i32),
}

impl PageMenu {
    pub fn run(&self, command: i32) {
        unsafe {
            let _ = self.args.SetSelectedCommandId(command);
        }
    }
}

impl Drop for PageMenu {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

impl std::fmt::Debug for PageMenu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PageMenu({:?}, {} items)", self.target.kind, self.items.len())
    }
}

/// The engine's rows, submenus flattened (`Parent › child`), separators dropped.
unsafe fn menu_items(list: &ICoreWebView2ContextMenuItemCollection, prefix: &str, out: &mut Vec<lepton::ctxmenu::EngineItem>) -> windows::core::Result<()> {
    let mut n = 0u32;
    list.Count(&mut n)?;
    for i in 0..n {
        let it = list.GetValueAtIndex(i)?;
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
        it.Kind(&mut kind)?;
        let (mut p, mut q) = (PWSTR::null(), PWSTR::null());
        it.Name(&mut p)?;
        it.Label(&mut q)?;
        let (name, label) = (take(p), take(q));
        let label = if prefix.is_empty() { label } else { format!("{prefix} › {label}") };
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            continue;
        }
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
            menu_items(&it.Children()?, &label.replace('&', ""), out)?;
            continue;
        }
        let (mut id, mut on, mut checked) = (0, BOOL(0), BOOL(0));
        it.CommandId(&mut id)?;
        it.IsEnabled(&mut on)?;
        it.IsChecked(&mut checked)?;
        let check = kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX || kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO;
        out.push(lepton::ctxmenu::EngineItem { id, name, label, enabled: on.as_bool(), checked: check.then_some(checked.as_bool()) });
    }
    Ok(())
}

unsafe fn menu_target(t: &ICoreWebView2ContextMenuTarget) -> windows::core::Result<lepton::ctxmenu::Target> {
    use lepton::ctxmenu::{Kind, Target};
    let str_if = |has: &dyn Fn(*mut BOOL) -> windows::core::Result<()>, get: &dyn Fn(*mut PWSTR) -> windows::core::Result<()>| -> Option<String> {
        let mut b = BOOL(0);
        has(&mut b).ok()?;
        if !b.as_bool() {
            return None;
        }
        let mut p = PWSTR::null();
        get(&mut p).ok()?;
        Some(take(p)).filter(|s| !s.is_empty())
    };
    let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
    t.Kind(&mut kind)?;
    let mut editable = BOOL(0);
    t.IsEditable(&mut editable)?;
    let mut p = PWSTR::null();
    t.PageUri(&mut p)?;
    let page = pages::to_display(&take(p));
    Ok(Target {
        kind: match kind {
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => Kind::Image,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT => Kind::Selection,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => Kind::Audio,
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => Kind::Video,
            _ => Kind::Page,
        },
        editable: editable.as_bool(),
        link: str_if(&|b| t.HasLinkUri(b), &|p| t.LinkUri(p)).map(|u| pages::to_display(&u)),
        src: str_if(&|b| t.HasSourceUri(b), &|p| t.SourceUri(p)),
        selection: str_if(&|b| t.HasSelection(b), &|p| t.SelectionText(p)),
        internal: pages::is_internal(&page),
        gestures_off: None,
        dark_off: None,
        dual: false,
        page,
    })
}

pub struct Page {
    pub view: WebView,
    hole_rects: Vec<[i32; 5]>,
    size: (i32, i32),
    /// Last `set_bounds` (an unchanged one is skipped).
    bounds: Option<(i32, i32, i32, i32, i32)>,
    /// Corner radius of the page card, physical pixels.
    radius: i32,
    /// Right-click shows the browser's menu (off: the engine's, e.g. in a floating window).
    own_menu: std::rc::Rc<std::cell::Cell<bool>>,
}

fn take(p: PWSTR) -> String {
    CoTaskMemPWSTR::from(p).to_string()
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

impl Page {
    /// Creates a page as a child of `parent`, hidden until [`Page::show`]. `url` None: nothing
    /// is loaded (the engine loads a [`Popup`]'s page itself).
    pub fn create(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: Option<&str>, private: bool) -> std::result::Result<Page, String> {
        Page::build(engine, parent, id, url, None, private)
    }

    /// An extension's popup; `tab`: the address on screen.
    pub fn create_popup(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: &str, tab: &str) -> std::result::Result<Page, String> {
        let js = EXT_JS.replace("__TAB__", &serde_json::Value::from(tab).to_string());
        Page::build(engine, parent, id, Some(url), Some(&js), false)
    }

    fn build(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: Option<&str>, js: Option<&str>, private: bool) -> std::result::Result<Page, String> {
        let mut b = WebViewBuilder::new_with_web_context(&mut engine.context)
            .with_incognito(private)
            .with_visible(false)
            // wry focuses a new page by default, which activates its window: never on the test desktop
            .with_focused(crate::platform::test_desktop().is_none())
            .with_devtools(true)
            .with_https_scheme(true)
            .with_background_color((0x12, 0x13, 0x15, 255))
            .with_theme(wry::Theme::Dark)
            .with_initialization_script(DIRTY_JS)
            .with_initialization_script(CANVAS_JS)
            .with_initialization_script(STORE_JS)
            .with_custom_protocol(pages::SCHEME.into(), |_id, req| pages::serve(req))
            .with_ipc_handler(move |req| {
                let from = req.uri().to_string();
                let from_internal = from.starts_with(pages::ORIGIN);
                let body = req.into_body();
                if let Some(n) = body.strip_prefix("painted:") {
                    push(Ev::Page(id, PageEv::Painted(n.parse().unwrap_or(0))));
                } else if body.starts_with("dirty:") {
                    push(Ev::Page(id, PageEv::FormDirty(body == "dirty:1")));
                } else if let Some(y) = body.strip_prefix("scroll:").and_then(|y| y.parse().ok()) {
                    push(Ev::Page(id, PageEv::Scrolled(y)));
                } else if let Some(cmd) = body.strip_prefix("pip:") {
                    if let Some(m) = PipMsg::parse(cmd) {
                        push(Ev::Page(id, PageEv::Pip(m)));
                    }
                } else if let Some(m) = body.strip_prefix("ext:").filter(|_| id == crate::browser::extensions::POPUP) {
                    push(Ev::Page(id, PageEv::ExtPopup(m.into())));
                } else if body == "store:add" && from.starts_with(lepton::extensions::STORE) {
                    push(Ev::Page(id, PageEv::StoreAdd(from)));
                } else if from_internal {
                    push(Ev::Page(id, PageEv::Ipc(body)));
                }
            })
            // Always on: every page of one profile must use the same environment options.
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(BROWSER_ARGS);
        if let Some(js) = js {
            b = b.with_initialization_script(js);
        }
        if let Some(url) = url {
            b = b.with_url(pages::to_load(url));
        }
        if let Some(env) = &engine.env {
            b = b.with_environment(env.clone());
        }
        let view = b.build_as_child(parent).map_err(|e| format!("웹 페이지를 만들지 못했습니다: {e}"))?;
        if engine.env.is_none() {
            engine.env = Some(view.environment());
        }
        // the browser's own right-click menu, except in an extension's popup
        let own_menu = std::rc::Rc::new(std::cell::Cell::new(js.is_none()));
        unsafe { hook(&view, id, own_menu.clone()) }.map_err(|e| format!("웹 페이지 이벤트를 연결하지 못했습니다: {e}"))?;
        Ok(Page { view, hole_rects: vec![], size: (0, 0), bounds: None, radius: 0, own_menu })
    }

    pub fn navigate(&self, url: &str) {
        let _ = self.view.load_url(&pages::to_load(url));
    }
    pub fn back(&self) {
        unsafe {
            let _ = self.view.webview().GoBack();
        }
    }
    pub fn forward(&self) {
        unsafe {
            let _ = self.view.webview().GoForward();
        }
    }
    pub fn reload(&self) {
        let _ = self.view.reload();
    }
    pub fn stop(&self) {
        unsafe {
            let _ = self.view.webview().Stop();
        }
    }
    pub fn devtools(&self) {
        self.view.open_devtools();
    }
    pub fn focus(&self) {
        if crate::platform::test_desktop().is_some() {
            return; // focusing activates the window: a test run must not switch the user's desktop
        }
        let _ = self.view.focus();
    }
    pub fn focus_parent(&self) {
        if crate::platform::test_desktop().is_some() {
            return;
        }
        let _ = self.view.focus_parent();
    }
    pub fn eval(&self, js: &str) {
        let _ = self.view.evaluate_script(js);
    }
    pub fn set_muted(&self, muted: bool) {
        let w = self.webview();
        if let Ok(w8) = w.cast::<ICoreWebView2_8>() {
            let _ = unsafe { w8.SetIsMuted(muted) };
        }
    }

    /// Places the page (physical pixels, relative to the parent window).
    pub fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32) {
        if self.bounds == Some((x, y, w, h, radius)) {
            return;
        }
        self.bounds = Some((x, y, w, h, radius));
        self.radius = radius;
        let _ = self.view.set_bounds(Rect {
            position: PhysicalPosition::new(x, y).into(),
            size: PhysicalSize::new(w.max(1) as u32, h.max(1) as u32).into(),
        });
        self.size = (w, h);
        self.apply_region();
    }

    /// Moves the page into another window (floating window, or back to the main window).
    pub fn reparent(&mut self, hwnd: isize) -> std::result::Result<(), String> {
        use wry::WebViewExtWindows;
        self.bounds = None;
        self.view.reparent(hwnd).map_err(|e| format!("페이지를 옮기지 못했습니다: {e}"))
    }

    pub fn show(&self, visible: bool) {
        let _ = self.view.set_visible(visible);
    }

    /// Shows the page outside the window's edge: it draws there, unseen, until [`Page::settle`].
    /// (Under the last page it would still flash: the engine's first frame ignores the order.)
    pub fn show_aside(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOSIZE};
        use wry::WebViewExtWindows;
        unsafe {
            let _ = SetWindowPos(self.view.hwnd(), Some(HWND_BOTTOM), 20000, 0, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.show(true);
    }

    /// Back to its place, drawn.
    pub fn settle(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
        use wry::WebViewExtWindows;
        if let Some((x, y, ..)) = self.bounds {
            unsafe {
                let _ = SetWindowPos(self.view.hwnd(), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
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
        let hwnd = self.view.hwnd();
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

    /// WebView2 draws its own find bar.
    pub fn own_find(&self) -> bool {
        false
    }

    pub fn find(&self, _text: &str, _forward: bool, _next: bool) {}

    pub fn refind(&self, _text: &str) {}
    pub fn stop_find(&self) {}

    /// Opens WebView2's own find bar (it answers Ctrl+F once the page has the keyboard).
    pub fn open_find(&self) {
        crate::platform::send_ctrl_key(b'F');
    }

    /// Page zoom, percent of normal.
    pub fn set_zoom(&self, percent: u32) {
        let _ = self.view.zoom(percent.clamp(25, 500) as f64 / 100.0);
    }

    /// Back / forward state on demand (WebView2 reports it with an event instead).
    pub fn history(&self) -> Option<(bool, bool)> {
        None
    }

    pub fn webview(&self) -> ICoreWebView2 {
        self.view.webview()
    }

    /// Right-click shows the browser's menu (true) or the engine's own (a floating window is
    /// too small for it and draws no menus).
    pub fn set_own_menu(&self, on: bool) {
        self.own_menu.set(on);
    }

    /// A PNG of what the page shows now, reported as [`PageEv::Captured`].
    pub fn capture(&self, id: TabId, copy: bool) {
        use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
        use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
        let Ok(stream) = (unsafe { CreateStreamOnHGlobal(Default::default(), true) }) else { return };
        let st: IStream = stream.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
            let png = if hr.is_ok() {
                unsafe {
                    let _ = st.Seek(0, STREAM_SEEK_SET, None);
                }
                read_stream_all(&st)
            } else {
                vec![]
            };
            push(Ev::Page(id, PageEv::Captured(png, copy)));
            Ok(())
        }));
        if let Err(e) = unsafe { self.view.webview().CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &done) } {
            crate::log::line(&format!("capture: {e}"));
            push(Ev::Page(id, PageEv::Captured(vec![], copy)));
        }
    }
}

/// A whole COM stream (a screen capture: up to 64 MB).
fn read_stream_all(st: &windows::Win32::System::Com::IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let mut n = 0u32;
        let hr = unsafe { st.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) };
        if hr.is_err() || n == 0 || out.len() > 64 << 20 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    out
}

/// Reads a whole COM stream (favicons are small; capped at 1 MB).
fn read_stream(st: &windows::Win32::System::Com::IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let mut n = 0u32;
        let hr = unsafe { st.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) };
        if hr.is_err() || n == 0 || out.len() > 1 << 20 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    out
}

unsafe fn hook(view: &WebView, id: TabId, own_menu: std::rc::Rc<std::cell::Cell<bool>>) -> windows::core::Result<()> {
    let wv = view.webview();
    let ctl = view.controller();
    let mut token = Default::default();

    wv.add_SourceChanged(
        &SourceChangedEventHandler::create(Box::new(move |s, _| {
            if let Some(s) = s {
                let mut p = PWSTR::null();
                s.Source(&mut p)?;
                push(Ev::Page(id, PageEv::Url(pages::to_display(&take(p)))));
            }
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_DocumentTitleChanged(
        &DocumentTitleChangedEventHandler::create(Box::new(move |s, _| {
            if let Some(s) = s {
                let mut p = PWSTR::null();
                s.DocumentTitle(&mut p)?;
                push(Ev::Page(id, PageEv::Title(take(p))));
            }
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_HistoryChanged(
        &HistoryChangedEventHandler::create(Box::new(move |s, _| {
            if let Some(s) = s {
                let (mut b, mut f) = (BOOL(0), BOOL(0));
                s.CanGoBack(&mut b)?;
                s.CanGoForward(&mut f)?;
                push(Ev::Page(id, PageEv::History { back: b.as_bool(), forward: f.as_bool() }));
            }
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, _| {
            push(Ev::Page(id, PageEv::Loading(true)));
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
            push(Ev::Page(id, PageEv::Loading(false)));
            Ok(())
        })),
        &mut token,
    )?;
    // wry's own handler (none given) marks the request handled; ours then supplies the window
    wv.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut p = PWSTR::null();
            args.Uri(&mut p)?;
            let url = take(p);
            let mut size = BOOL(0);
            if let Ok(f) = args.WindowFeatures() {
                let _ = f.HasSize(&mut size);
            }
            let deferral = args.GetDeferral()?;
            let popup = Popup { args, deferral, sized: size.as_bool() };
            push(Ev::Page(id, PageEv::NewWindow(pages::to_display(&url), Some(std::rc::Rc::new(popup)))));
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            push(Ev::Page(id, PageEv::CloseWindow));
            Ok(())
        })),
        &mut token,
    )?;
    wv.add_ContainsFullScreenElementChanged(
        &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |s, _| {
            if let Some(s) = s {
                let mut v = BOOL(0);
                s.ContainsFullScreenElement(&mut v)?;
                push(Ev::Page(id, PageEv::FullScreen(v.as_bool())));
            }
            Ok(())
        })),
        &mut token,
    )?;
    if let Ok(wv15) = wv.cast::<ICoreWebView2_15>() {
        wv15.add_FaviconChanged(
            &FaviconChangedEventHandler::create(Box::new(move |s, _| {
                let Some(s) = s.and_then(|s| s.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                s.GetFavicon(
                    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                    &GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                        if hr.is_ok() {
                            if let Some(st) = stream {
                                push(Ev::Page(id, PageEv::Favicon(read_stream(&st))));
                            }
                        }
                        Ok(())
                    })),
                )?;
                Ok(())
            })),
            &mut token,
        )?;
    }
    if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
        wv8.add_IsDocumentPlayingAudioChanged(
            &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |s, _| {
                if let Some(s) = s.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                    let mut v = BOOL(0);
                    s.IsDocumentPlayingAudio(&mut v)?;
                    push(Ev::Page(id, PageEv::Audible(v.as_bool())));
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    super::downloads::hook(&wv, id)?;
    // our own right-click menu instead of Edge's (the engine waits for the pick)
    if let Ok(wv11) = wv.cast::<ICoreWebView2_11>() {
        wv11.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if !own_menu.get() {
                    return Ok(());
                }
                let mut items = vec![];
                menu_items(&args.MenuItems()?, "", &mut items)?;
                let target = menu_target(&args.ContextMenuTarget()?)?;
                let mut at = windows::Win32::Foundation::POINT::default();
                args.Location(&mut at)?;
                crate::log::line(&format!(
                    "menu {:?} edit={} link={} sel={} items={}",
                    target.kind,
                    target.editable,
                    target.link.is_some(),
                    target.selection.is_some(),
                    items.iter().map(|i| format!("{}{}", i.name, if i.enabled { "" } else { "(off)" })).collect::<Vec<_>>().join(",")
                ));
                args.SetHandled(true)?;
                let deferral = args.GetDeferral()?;
                let m = PageMenu { args, deferral, target, items, at: (at.x, at.y) };
                push(Ev::Page(id, PageEv::Menu(std::rc::Rc::new(m))));
                Ok(())
            })),
            &mut token,
        )?;
    }
    ctl.add_AcceleratorKeyPressed(
        &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                return Ok(());
            }
            let mut vk = 0u32;
            args.VirtualKey(&mut vk)?;
            if let Some(s) = shortcut(vk) {
                args.SetHandled(true)?;
                push(Ev::Key(id, s));
            }
            Ok(())
        })),
        &mut token,
    )?;
    ctl.add_GotFocus(
        &FocusChangedEventHandler::create(Box::new(move |_, _| {
            push(Ev::Page(id, PageEv::Focused));
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}
