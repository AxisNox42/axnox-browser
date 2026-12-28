//! WKWebView pages via wry (macOS). Events WebKit has no wry hook for (address changes inside
//! a page, sound, full screen, site icon, the browser's shortcuts) come from `keys.js`.
use crate::events::{push, Ev, PageEv, PipMsg};
use lepton::keys::{self, Shortcut};
use crate::pages;
use lepton::tabs::TabId;
use objc2::msg_send;
use objc2::runtime::AnyObject;
use raw_window_handle::HasWindowHandle;
use std::cell::Cell;
use std::path::PathBuf;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, WebViewExtMacOS};

const DIRTY_JS: &str = include_str!("../inject/dirty.js");
const CANVAS_JS: &str = include_str!("../inject/canvas.js");
const KEYS_JS: &str = include_str!("keys.js");
const FIND_JS: &str = include_str!("find.js");
/// Shown in the about window.
pub const ENGINE_NAME: &str = "WKWebView";
pub const PIP_JS: &str = include_str!("../inject/pip.js");

pub struct Engine {
    context: WebContext,
}

impl Engine {
    /// WebView2 shares one environment between pages; WebKit has nothing to hand out.
    pub fn env(&self) -> Option<&()> {
        None
    }

    pub fn new(data: PathBuf) -> Engine {
        Engine { context: WebContext::new(Some(data)) }
    }

    pub fn is_new(&self) -> bool {
        false
    }

    pub fn drop_private_context(&mut self) {}
}

pub struct Page {
    pub view: WebView,
    /// Size (physical px), corner radius and holes: together they make the layer mask.
    size: (i32, i32),
    radius: i32,
    holes: Vec<[i32; 4]>,
}

/// Random per run: messages from `keys.js` start with it (a site cannot read it).
fn token() -> &'static str {
    static T: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        std::time::SystemTime::now().hash(&mut h);
        std::process::id().hash(&mut h);
        let a = h.finish();
        (a ^ 0x9e37_79b9_7f4a_7c15).hash(&mut h);
        format!("{:016x}{:016x}|", a, h.finish())
    })
}

thread_local! {
    /// Modifier keys held now (from the window's events), for shortcuts typed in the chrome.
    static MODS: Cell<(bool, bool, bool, bool)> = const { Cell::new((false, false, false, false)) };
}

/// Called by the main window on every modifier change: (cmd, ctrl, shift, alt).
pub fn set_mods(cmd: bool, ctrl: bool, shift: bool, alt: bool) {
    MODS.with(|m| m.set((cmd, ctrl, shift, alt)));
}

/// The browser shortcut for a key going down now in the chrome (modifiers as last reported).
pub fn shortcut(vk: u32) -> Option<Shortcut> {
    let (cmd, ctrl, shift, alt) = MODS.with(Cell::get);
    keys::find_mac(vk, cmd, ctrl, shift, alt)
}

/// `keys.js` with this run's token and the shortcut table.
fn keys_js() -> String {
    let list: Vec<String> = keys::mac_combos().iter().map(|(vk, [m, c, s, a])| format!("[{vk},{m},{c},{s},{a}]")).collect();
    KEYS_JS.replace("__TOKEN__", token()).replace("__KEYS__", &format!("[{}]", list.join(",")))
}

/// Base64 (standard alphabet) to bytes; None on bad input.
fn unbase64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for ch in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in ch.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let b = n.to_be_bytes();
        out.extend_from_slice(&b[1..ch.len()]);
    }
    Some(out)
}

/// A message from `keys.js` (already without the token).
fn from_script(id: TabId, m: &str) {
    if let Some(k) = m.strip_prefix("key:") {
        let v: Vec<u32> = k.split(',').filter_map(|x| x.parse().ok()).collect();
        if let [vk, cmd, ctrl, shift, alt] = v[..] {
            if let Some(s) = keys::find_mac(vk, cmd == 1, ctrl == 1, shift == 1, alt == 1) {
                push(Ev::Key(id, s));
            }
        }
    } else if m == "focus" {
        push(Ev::Page(id, PageEv::Focused));
    } else if let Some(u) = m.strip_prefix("nav:") {
        push(Ev::Page(id, PageEv::Url(pages::to_display(u))));
        push(Ev::Page(id, PageEv::CheckHistory));
    } else if let Some(v) = m.strip_prefix("audio:") {
        push(Ev::Page(id, PageEv::Audible(v == "1")));
    } else if let Some(v) = m.strip_prefix("fs:") {
        push(Ev::Page(id, PageEv::FullScreen(v == "1")));
    } else if let Some(b) = m.strip_prefix("fav:") {
        if let Some(png) = unbase64(b).filter(|p| p.len() < 1 << 20) {
            push(Ev::Page(id, PageEv::Favicon(png)));
        }
    }
}

/// A new-window request kept connected to its opener: Windows only so far (WebKit wants the
/// new view inside its callback), so this is never made here.
#[derive(Debug)]
pub struct Popup {
    pub sized: bool,
}

impl Popup {
    pub fn adopt(&self, _p: &Page) -> bool {
        false
    }
}

/// A right-click menu request: WebKit shows its own menu, so this is never made here.
#[derive(Debug)]
#[allow(dead_code)]
pub struct PageMenu {
    pub target: lepton::ctxmenu::Target,
    pub items: Vec<lepton::ctxmenu::EngineItem>,
    pub at: (i32, i32),
}

impl PageMenu {
    pub fn run(&self, _command: i32) {}
}

impl Page {
    /// Right-click menu: WebKit's own here.
    pub fn set_own_menu(&self, _on: bool) {}

    /// A capture of the page: not on macOS yet.
    pub fn capture(&self, _id: TabId, _copy: bool) {}

    /// Creates a page as a child of `parent`, hidden until [`Page::show`].
    pub fn create(engine: &mut Engine, parent: &impl HasWindowHandle, id: TabId, url: Option<&str>, private: bool) -> std::result::Result<Page, String> {
        let keys = keys_js();
        let b = WebViewBuilder::new_with_web_context(&mut engine.context)
            .with_incognito(private)
            .with_url(pages::to_load(url.unwrap_or("about:blank")))
            .with_visible(false)
            .with_devtools(true)
            .with_initialization_script(&keys)
            .with_initialization_script(DIRTY_JS)
            .with_initialization_script(CANVAS_JS)
            .with_initialization_script(FIND_JS)
            .with_custom_protocol(pages::SCHEME.into(), |_id, req| pages::serve(req))
            .with_ipc_handler(move |req| {
                let from_internal = req.uri().to_string().starts_with(pages::ORIGIN);
                let body = req.into_body();
                if let Some(m) = body.strip_prefix(token()) {
                    from_script(id, m);
                } else if body.starts_with("dirty:") {
                    push(Ev::Page(id, PageEv::FormDirty(body == "dirty:1")));
                } else if let Some(y) = body.strip_prefix("scroll:").and_then(|y| y.parse().ok()) {
                    push(Ev::Page(id, PageEv::Scrolled(y)));
                } else if let Some(cmd) = body.strip_prefix("pip:") {
                    if let Some(m) = PipMsg::parse(cmd) {
                        push(Ev::Page(id, PageEv::Pip(m)));
                    }
                } else if from_internal {
                    push(Ev::Page(id, PageEv::Ipc(body)));
                }
            })
            .with_on_page_load_handler(move |ev, url| {
                push(Ev::Page(id, PageEv::Url(pages::to_display(&url))));
                push(Ev::Page(id, PageEv::Loading(matches!(ev, PageLoadEvent::Started))));
                push(Ev::Page(id, PageEv::CheckHistory));
            })
            .with_document_title_changed_handler(move |t| push(Ev::Page(id, PageEv::Title(t))))
            .with_download_started_handler(move |url, path| super::downloads::started(id, url, path))
            .with_download_completed_handler(super::downloads::completed)
            .with_new_window_req_handler(move |url, _| {
                push(Ev::Page(id, PageEv::NewWindow(url, None)));
                NewWindowResponse::Deny
            });
        let view = b.build_as_child(parent).map_err(|e| format!("웹 페이지를 만들지 못했습니다: {e}"))?;
        Ok(Page { view, size: (0, 0), radius: 0, holes: Vec::new() })
    }

    fn wk(&self) -> *mut AnyObject {
        objc2::rc::Retained::as_ptr(&self.view.webview()) as *mut AnyObject
    }

    pub fn navigate(&self, url: &str) {
        let _ = self.view.load_url(&pages::to_load(url));
    }
    pub fn back(&self) {
        let nil: *mut AnyObject = std::ptr::null_mut();
        unsafe {
            let _: *mut AnyObject = msg_send![self.wk(), goBack: nil];
        }
    }
    pub fn forward(&self) {
        let nil: *mut AnyObject = std::ptr::null_mut();
        unsafe {
            let _: *mut AnyObject = msg_send![self.wk(), goForward: nil];
        }
    }
    pub fn reload(&self) {
        let _ = self.view.reload();
    }
    pub fn stop(&self) {
        let nil: *mut AnyObject = std::ptr::null_mut();
        unsafe {
            let _: () = msg_send![self.wk(), stopLoading: nil];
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
    pub fn set_muted(&self, muted: bool) {
        let m = if muted { "true" } else { "false" };
        self.eval(&format!("document.querySelectorAll('video,audio').forEach(e=>{{e.muted={m};}})"));
    }

    /// Places the page (physical pixels, relative to the parent window), with rounded corners.
    pub fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32) {
        let _ = self.view.set_bounds(Rect {
            position: PhysicalPosition::new(x, y).into(),
            size: PhysicalSize::new(w.max(1) as u32, h.max(1) as u32).into(),
        });
        if (w, h) != self.size || radius != self.radius {
            self.size = (w, h);
            self.radius = radius;
            self.apply_mask();
        }
    }

    /// Clips the page's layer: rounded corners, minus the holes (even-odd path).
    fn apply_mask(&self) {
        unsafe { mask::apply(self.wk(), self.size, self.radius, &self.holes) }
    }

    /// Moves the page into another window (`window` is an NSWindow).
    pub fn reparent(&self, window: isize) -> std::result::Result<(), String> {
        use wry::WebViewExtMacOS;
        if window == 0 {
            return Err("창이 아직 없습니다".into());
        }
        self.view.reparent(window as *mut _).map_err(|e| format!("페이지를 옮기지 못했습니다: {e}"))
    }

    pub fn show(&self, visible: bool) {
        let _ = self.view.set_visible(visible);
    }

    /// Windows covers the switch between pages with the last one; here it is never needed.
    pub fn show_aside(&self) {
        self.show(true);
    }
    pub fn settle(&self) {}

    /// Cuts holes (page coordinates, physical pixels) where the chrome draws over the page.
    pub fn set_holes(&mut self, holes: Vec<[i32; 5]>) {
        // corners are round on Windows only
        let holes: Vec<[i32; 4]> = holes.into_iter().map(|[x, y, w, h, _]| [x, y, w, h]).collect();
        if holes != self.holes {
            self.holes = holes;
            self.apply_mask();
        }
    }

    /// WebKit draws its own find bar.
    pub fn own_find(&self) -> bool {
        false
    }

    pub fn find(&self, _text: &str, _forward: bool, _next: bool) {}

    pub fn refind(&self, _text: &str) {}
    pub fn stop_find(&self) {}

    /// Opens the in-page find bar (`find.js`).
    pub fn open_find(&self) {
        let _ = self.view.evaluate_script("document.dispatchEvent(new Event('axnox-find'))");
    }

    pub fn set_zoom(&self, percent: u32) {
        let _ = self.view.zoom(percent.clamp(25, 500) as f64 / 100.0);
    }

    pub fn history(&self) -> Option<(bool, bool)> {
        unsafe {
            let back: bool = msg_send![self.wk(), canGoBack];
            let forward: bool = msg_send![self.wk(), canGoForward];
            Some((back, forward))
        }
    }

    /// Extensions are not offered on macOS yet.
    pub fn create_popup(_engine: &mut Engine, _parent: &impl HasWindowHandle, _id: TabId, _url: &str, _tab: &str) -> std::result::Result<Page, String> {
        Err("Mac 버전에서는 아직 확장 프로그램을 쓸 수 없습니다".into())
    }

    pub fn webview(&self) -> &WebView {
        &self.view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        assert_eq!(unbase64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(unbase64("aGk=").unwrap(), b"hi");
        assert!(unbase64("a$b=").is_none());
    }
}

/// The page's layer mask (CAShapeLayer + CGPath), the macOS side of the Windows window region.
mod mask {
    use objc2::encode::{Encode, Encoding, RefEncode};
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use std::ffi::c_void;

    #[repr(transparent)]
    #[derive(Clone, Copy)]
    struct CGPathRef(*const c_void);
    unsafe impl Encode for CGPathRef {
        const ENCODING: Encoding = Encoding::Pointer(&Encoding::Struct("CGPath", &[]));
    }
    unsafe impl RefEncode for CGPathRef {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPathCreateMutable() -> *mut c_void;
        fn CGPathAddRect(path: *mut c_void, m: *const c_void, rect: NSRect);
        fn CGPathAddRoundedRect(path: *mut c_void, m: *const c_void, rect: NSRect, rx: f64, ry: f64);
        fn CGPathRelease(path: *mut c_void);
    }
    #[link(name = "QuartzCore", kind = "framework")]
    extern "C" {}

    fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(w.max(0.0), h.max(0.0)))
    }

    /// `wk` is the WKWebView; sizes are physical px.
    pub unsafe fn apply(wk: *mut AnyObject, size: (i32, i32), radius: i32, holes: &[[i32; 4]]) {
        if wk.is_null() {
            return;
        }
        let _: () = msg_send![wk, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![wk, layer];
        if layer.is_null() {
            return;
        }
        let nil: *mut AnyObject = std::ptr::null_mut();
        if holes.is_empty() && radius <= 0 {
            let _: () = msg_send![layer, setMask: nil];
            return;
        }
        let window: *mut AnyObject = msg_send![wk, window];
        let scale: f64 = if window.is_null() { 1.0 } else { msg_send![window, backingScaleFactor] };
        let s = |v: i32| v as f64 / scale;
        let (w, h) = (s(size.0), s(size.1));
        // AppKit layers count y up unless the contents are flipped
        let flipped: bool = msg_send![layer, contentsAreFlipped];
        let y_of = |y: f64, hh: f64| if flipped { y } else { h - y - hh };

        let path = CGPathCreateMutable();
        let r = s(radius).min(w / 2.0).min(h / 2.0);
        if r > 0.0 {
            CGPathAddRoundedRect(path, std::ptr::null(), rect(0.0, 0.0, w, h), r, r);
        } else {
            CGPathAddRect(path, std::ptr::null(), rect(0.0, 0.0, w, h));
        }
        for [x, y, hw, hh] in holes {
            let (hw, hh) = (s(*hw), s(*hh));
            CGPathAddRect(path, std::ptr::null(), rect(s(*x), y_of(s(*y), hh), hw, hh));
        }
        let shape: *mut AnyObject = msg_send![objc2::class!(CAShapeLayer), layer];
        let _: () = msg_send![shape, setFrame: rect(0.0, 0.0, w, h)];
        let _: () = msg_send![shape, setPath: CGPathRef(path)];
        let rule = NSString::from_str("even-odd");
        let _: () = msg_send![shape, setFillRule: &*rule];
        let _: () = msg_send![layer, setMask: shape];
        CGPathRelease(path);
    }
}
