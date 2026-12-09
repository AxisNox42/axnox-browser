//! WebView2 pages via wry, plus the WebView2-only parts wry doesn't expose
//! (source/history/fullscreen/audio events, accelerator keys, suspend, window regions).
use crate::events::{push, Ev, PageEv, Shortcut};
use crate::pages;
use axnox_browser::tabs::TabId;
use raw_window_handle::HasWindowHandle;
use std::path::PathBuf;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, PWSTR};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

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
}

pub struct Page {
    pub view: WebView,
    hole_rects: Vec<[i32; 4]>,
    size: (i32, i32),
    /// Corner radius of the page card, physical pixels.
    radius: i32,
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
    let key = char::from_u32(vk).unwrap_or('\0');
    Some(match (ctrl, shift, alt, vk) {
        (true, false, false, _) if key == 'T' => Shortcut::NewTab,
        (true, false, false, _) if key == 'W' => Shortcut::CloseTab,
        (true, false, false, _) if key == 'L' => Shortcut::FocusAddress,
        (true, true, false, _) if key == 'T' => Shortcut::Reopen,
        (true, false, false, 0x09) => Shortcut::NextTab,
        (true, true, false, 0x09) => Shortcut::PrevTab,
        (true, false, false, 0x31..=0x38) => Shortcut::TabAt((vk - 0x31) as usize),
        (true, false, false, 0x39) => Shortcut::LastTab,
        (false, false, true, _) if key == 'D' => Shortcut::FocusAddress,
        (false, false, false, 0x75) => Shortcut::FocusAddress, // F6
        (false, false, false, 0x7A) => Shortcut::Fullscreen,   // F11
        (false, false, false, 0x70) => Shortcut::Help,         // F1
        (true, false, false, 0xBC) => Shortcut::Settings,      // Ctrl+,
        (true, false, true, _) if key == 'C' => Shortcut::Compact,
        (true, false, false, _) if key == 'J' => Shortcut::Downloads,
        (true, false, true, 0xDC) => Shortcut::SplitRight, // Ctrl+Alt+backslash
        (true, false, true, 0xBD) => Shortcut::SplitDown,  // Ctrl+Alt+minus
        (true, false, true, _) if key == 'U' => Shortcut::Ungroup,
        (true, false, true, _) if key == 'P' => Shortcut::Pip,
        _ => return None,
    })
}

impl Page {
    /// Creates a page as a child of `parent`, hidden until [`Page::show`].
    pub fn create(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: &str) -> std::result::Result<Page, String> {
        let mut b = WebViewBuilder::new_with_web_context(&mut engine.context)
            .with_url(pages::to_load(url))
            .with_visible(false)
            .with_devtools(true)
            .with_https_scheme(true)
            .with_background_color((0x12, 0x13, 0x15, 255))
            .with_theme(wry::Theme::Dark)
            .with_initialization_script(DIRTY_JS)
            .with_initialization_script(CANVAS_JS)
            .with_custom_protocol(pages::SCHEME.into(), |_id, req| pages::serve(req))
            .with_ipc_handler(move |req| {
                let from_internal = req.uri().to_string().starts_with(pages::ORIGIN);
                let body = req.into_body();
                if body.starts_with("dirty:") {
                    push(Ev::Page(id, PageEv::FormDirty(body == "dirty:1")));
                } else if let Some(cmd) = body.strip_prefix("pip:") {
                    // only these words from any site: the PIP bar the app put in the page
                    if matches!(cmd, "found" | "none" | "back" | "close" | "drag") {
                        push(Ev::Page(id, PageEv::Pip(cmd.to_string())));
                    }
                } else if from_internal {
                    push(Ev::Page(id, PageEv::Ipc(body)));
                }
            })
            .with_new_window_req_handler(move |url, _| {
                push(Ev::Page(id, PageEv::NewWindow(url)));
                NewWindowResponse::Deny
            })
            // Always on: every page of one profile must use the same environment options.
            .with_browser_extensions_enabled(true)
            .with_additional_browser_args(BROWSER_ARGS);
        if let Some(env) = &engine.env {
            b = b.with_environment(env.clone());
        }
        let view = b.build_as_child(parent).map_err(|e| format!("웹 페이지를 만들지 못했습니다: {e}"))?;
        if engine.env.is_none() {
            engine.env = Some(view.environment());
        }
        unsafe { hook(&view, id) }.map_err(|e| format!("웹 페이지 이벤트를 연결하지 못했습니다: {e}"))?;
        Ok(Page { view, hole_rects: vec![], size: (0, 0), radius: 0 })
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
        let _ = self.view.focus();
    }
    pub fn focus_parent(&self) {
        let _ = self.view.focus_parent();
    }
    pub fn eval(&self, js: &str) {
        let _ = self.view.evaluate_script(js);
    }

    /// Places the page (physical pixels, relative to the parent window).
    pub fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32) {
        self.radius = radius;
        let _ = self.view.set_bounds(Rect {
            position: PhysicalPosition::new(x, y).into(),
            size: PhysicalSize::new(w.max(1) as u32, h.max(1) as u32).into(),
        });
        self.size = (w, h);
        self.apply_region();
    }

    /// Moves the page into another window (floating window, or back to the main window).
    pub fn reparent(&self, hwnd: isize) -> std::result::Result<(), String> {
        use wry::WebViewExtWindows;
        self.view.reparent(hwnd).map_err(|e| format!("페이지를 옮기지 못했습니다: {e}"))
    }

    pub fn show(&self, visible: bool) {
        let _ = self.view.set_visible(visible);
    }

    /// Cuts holes (page coordinates, physical pixels) where the chrome draws over the page.
    pub fn set_holes(&mut self, holes: Vec<[i32; 4]>) {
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
            for [x, y, w, h] in &self.hole_rects {
                let hole = CreateRectRgn(*x, *y, x + w, y + h);
                CombineRgn(Some(rgn), Some(rgn), Some(hole), RGN_DIFF);
                let _ = DeleteObject(hole.into());
            }
            // The window owns the region from here on.
            SetWindowRgn(hwnd, Some(rgn), true);
        }
    }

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

unsafe fn hook(view: &WebView, id: TabId) -> windows::core::Result<()> {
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
