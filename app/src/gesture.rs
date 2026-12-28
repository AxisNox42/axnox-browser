//! Mouse gestures on the engine's pages (shapes and actions: `lepton::gesture`).
//!
//! The engine's windows are made on the app's thread, so a message hook on this one thread sees
//! their mouse messages before they do (nothing system-wide). A right press on a page is held
//! back; if it turns out to be a click, it is sent again as it was, so the page and the
//! right-click menu never know. A gesture never reaches the page at all.
use crate::events::{push, Ev, PageEv};
use lepton::gesture::{self, Choices, Dir, Drawing};
use lepton::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

const MK_RBUTTON: usize = 0x0002;
/// Posted by the trail window to itself: it lost the mouse (another window took over).
const LOST: u32 = WM_APP + 0x47;

/// The trail: color (0xRRGGBB), and the half width of the line and of its dark edge (logical px).
const LINE: u32 = 0x8b97ff;
const LINE_R: f32 = 2.0;
const EDGE_R: f32 = 3.5;
const EDGE_ALPHA: f32 = 0.45;

enum State {
    Idle,
    /// The right button is down on a page.
    Down(Held),
    /// Called off: nothing happens until the button is up.
    Off,
}

struct Held {
    /// The press as it came, to send again.
    msg: (HWND, u32, WPARAM, LPARAM),
    page: HWND,
    tab: TabId,
    scale: f32,
    drawing: Drawing,
    last: POINT,
    trail: Option<Layer>,
    name: Option<Layer>,
    shown: Vec<Dir>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(true) };
    static OWN: RefCell<Choices> = const { RefCell::new(Choices::new()) };
    /// Websites where the right button is the page's: from the settings, and from private windows
    /// (never written down, until the browser closes).
    static OFF: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static OFF_PRIVATE: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    /// The website each page window shows.
    static SITES: RefCell<HashMap<isize, String>> = RefCell::new(HashMap::new());
    static HOOKED: Cell<bool> = const { Cell::new(false) };
    static PAGES: RefCell<HashMap<isize, Rc<Cell<TabId>>>> = RefCell::new(HashMap::new());
    static STATE: RefCell<State> = const { RefCell::new(State::Idle) };
    /// Right presses of our own on their way back to the page.
    static AGAIN: Cell<u32> = const { Cell::new(0) };
}

/// The settings took effect.
pub fn set(s: &lepton::store::Settings) {
    ON.with(|o| o.set(s.mouse_gestures));
    OWN.with(|o| o.borrow_mut().clone_from(&s.gesture_actions));
    OFF.with(|o| o.borrow_mut().clone_from(&s.gesture_off_sites));
}

pub fn site_off(site: &str) -> bool {
    [&OFF, &OFF_PRIVATE].iter().any(|l| l.with(|l| gesture::covering(&l.borrow(), site).is_some()))
}

/// Turned off on `site` from a private window, or on again.
pub fn set_private_off(site: &str, off: bool) {
    OFF_PRIVATE.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|e| gesture::covering(std::slice::from_ref(e), site).is_none());
        if off {
            l.push(site.to_string());
        }
    });
}

/// The page in this window went to another address.
pub fn page_at(h: HWND, url: &str) {
    SITES.with(|s| match gesture::site(url) {
        Some(site) => s.borrow_mut().insert(h.0 as isize, site),
        None => s.borrow_mut().remove(&(h.0 as isize)),
    });
}

/// The window is going away.
pub fn forget_page(h: HWND) {
    remove_page(h);
    SITES.with(|s| s.borrow_mut().remove(&(h.0 as isize)));
}

fn action(d: &Drawing) -> Option<gesture::Action> {
    OWN.with(|o| gesture::action(d.dirs(), &o.borrow()))
}

/// A page's window (the engine's outer one) is there.
pub fn add_page(h: HWND, tab: Rc<Cell<TabId>>) {
    PAGES.with(|p| p.borrow_mut().insert(h.0 as isize, tab));
    if !HOOKED.with(|k| k.replace(true)) {
        if let Err(e) = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(hook), None, GetCurrentThreadId()) } {
            crate::log::line(&format!("gesture: no hook: {e}"));
        }
    }
}

pub fn remove_page(h: HWND) {
    PAGES.with(|p| p.borrow_mut().remove(&(h.0 as isize)));
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // only messages really taken off the queue (not ones that are just looked at)
        if code == HC_ACTION as i32 && w.0 as u32 & PM_REMOVE.0 != 0 {
            let m = &mut *(l.0 as *mut MSG);
            let mouse = (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m.message);
            if (mouse || m.message == WM_KEYDOWN || m.message == LOST) && take(m) {
                m.message = WM_NULL;
                m.wParam = WPARAM(0);
                m.lParam = LPARAM(0);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// The page a window belongs to: its outer window and tab.
fn page_of(mut h: HWND) -> Option<(HWND, TabId)> {
    PAGES.with(|p| {
        let p = p.borrow();
        while !h.is_invalid() {
            if let Some(t) = p.get(&(h.0 as isize)) {
                return Some((h, t.get()));
            }
            h = unsafe { GetAncestor(h, GA_PARENT) };
        }
        None
    })
}

/// Where the message happened, on the screen.
fn screen_point(m: &MSG) -> POINT {
    let mut p = POINT { x: m.lParam.0 as i16 as i32, y: (m.lParam.0 >> 16) as i16 as i32 };
    unsafe {
        let _ = ClientToScreen(m.hwnd, &mut p);
    }
    p
}

/// Looks at a message; true: the window it was for must not get it.
fn take(m: &MSG) -> bool {
    let state = STATE.with(|s| s.replace(State::Idle));
    let (next, eaten) = step(state, m);
    STATE.with(|s| *s.borrow_mut() = next);
    eaten
}

fn step(state: State, m: &MSG) -> (State, bool) {
    match state {
        State::Idle => {
            if m.message != WM_RBUTTONDOWN && m.message != WM_RBUTTONDBLCLK {
                return (State::Idle, false);
            }
            // a press sent again after a click
            if AGAIN.with(|a| a.get()) > 0 {
                AGAIN.with(|a| a.set(a.get() - 1));
                return (State::Idle, false);
            }
            if !ON.with(Cell::get) {
                return (State::Idle, false);
            }
            let Some((page, tab)) = page_of(m.hwnd) else { return (State::Idle, false) };
            if SITES.with(|s| s.borrow().get(&(page.0 as isize)).is_some_and(|s| site_off(s))) {
                return (State::Idle, false);
            }
            let p = screen_point(m);
            let scale = unsafe { GetDpiForWindow(page) }.max(96) as f32 / 96.;
            let held = Held {
                msg: (m.hwnd, m.message, m.wParam, m.lParam),
                page,
                tab,
                scale,
                drawing: Drawing::new(p.x as f32 / scale, p.y as f32 / scale),
                last: p,
                trail: None,
                name: None,
                shown: vec![],
            };
            (State::Down(held), true)
        }
        State::Down(mut h) => match m.message {
            WM_MOUSEMOVE => {
                if m.wParam.0 & MK_RBUTTON == 0 {
                    // let go where we couldn't see it
                    let (at, was) = (screen_point(m), h.last);
                    crate::log::line(&format!("gesture: off (button is up: {:#x} at {},{} after {},{})", m.wParam.0, at.x, at.y, was.x, was.y));
                    h.end();
                    return (State::Idle, false);
                }
                h.moved(screen_point(m));
                (State::Down(h), true)
            }
            WM_RBUTTONUP => {
                h.moved(screen_point(m));
                h.end();
                if h.drawing.started() {
                    let act = action(&h.drawing);
                    crate::log::line(&format!("gesture: {:?} {act:?}", h.drawing.dirs()));
                    if let Some(a) = act {
                        push(Ev::Page(h.tab, PageEv::Gesture(a)));
                    }
                } else {
                    h.press_again();
                    unsafe {
                        let _ = PostMessageW(Some(m.hwnd), m.message, m.wParam, m.lParam);
                    }
                }
                (State::Idle, true)
            }
            WM_KEYDOWN if h.drawing.started() && m.wParam.0 == VK_ESCAPE.0 as usize => {
                h.end();
                (State::Off, true)
            }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                h.end();
                if h.drawing.started() {
                    return (State::Off, true);
                }
                // two buttons at once is the page's business: it gets both, in order
                h.press_again();
                unsafe {
                    let _ = PostMessageW(Some(m.hwnd), m.message, m.wParam, m.lParam);
                }
                (State::Idle, true)
            }
            LOST => {
                let ours = h.trail.as_ref().is_some_and(|t| t.hwnd == unsafe { GetCapture() });
                if ours {
                    return (State::Down(h), true);
                }
                crate::log::line(&format!("gesture: off (capture went to {:?})", unsafe { GetCapture() }));
                h.end();
                (State::Off, true)
            }
            _ => (State::Down(h), false),
        },
        State::Off => match m.message {
            WM_RBUTTONUP => (State::Idle, true),
            // the button went up elsewhere
            WM_MOUSEMOVE if m.wParam.0 & MK_RBUTTON == 0 => (State::Idle, false),
            // a new press: the last one's end was never seen
            WM_RBUTTONDOWN => step(State::Idle, m),
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | LOST => (State::Off, true),
            _ => (State::Off, false),
        },
    }
}

impl Held {
    fn press_again(&self) {
        let (h, msg, w, l) = self.msg;
        AGAIN.with(|a| a.set(a.get() + 1));
        if unsafe { PostMessageW(Some(h), msg, w, l) }.is_err() {
            AGAIN.with(|a| a.set(a.get() - 1));
        }
    }

    fn moved(&mut self, p: POINT) {
        let from = std::mem::replace(&mut self.last, p);
        if !self.drawing.to(p.x as f32 / self.scale, p.y as f32 / self.scale) {
            self.last = from; // the line starts where the button went down
            return;
        }
        let root = unsafe { GetAncestor(self.page, GA_ROOT) };
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.page, &mut r);
        }
        if self.trail.is_none() {
            self.trail = Layer::new(root, r.right - r.left, r.bottom - r.top);
            if let Some(t) = &self.trail {
                t.show(root, r.left, r.top);
                // the rest of the stroke is ours, wherever the pointer goes
                unsafe { SetCapture(t.hwnd) };
            }
        }
        if let Some(t) = &mut self.trail {
            let at = |p: POINT| ((p.x - r.left) as f32, (p.y - r.top) as f32);
            t.line(at(from), at(p), self.scale);
        }
        if self.shown != self.drawing.dirs() {
            self.shown = self.drawing.dirs().to_vec();
            self.name = action(&self.drawing).and_then(|a| Layer::name(root, &text(&self.shown, a), self.scale));
            if let Some(n) = &self.name {
                let y = r.bottom - n.h - (48. * self.scale) as i32;
                n.show(root, r.left + (r.right - r.left - n.w) / 2, y.max(r.top));
            }
        }
    }

    /// Takes the trail away and lets the mouse go.
    fn end(&mut self) {
        self.name = None;
        if let Some(t) = self.trail.take() {
            unsafe {
                if GetCapture() == t.hwnd {
                    let _ = ReleaseCapture();
                }
            }
        }
    }
}

fn text(dirs: &[Dir], a: gesture::Action) -> String {
    format!("{}  {}", gesture::arrows(dirs), gesture::label(a))
}

unsafe extern "system" fn layer_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CAPTURECHANGED {
            let _ = PostMessageW(Some(h), LOST, WPARAM(0), LPARAM(0));
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// A see-through picture above the pages (premultiplied BGRA), clicks go through it.
struct Layer {
    hwnd: HWND,
    dc: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.dib.into());
            let _ = DeleteDC(self.dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl Layer {
    /// Empty and hidden.
    fn new(root: HWND, w: i32, h: i32) -> Option<Layer> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            let class = w!("LutraGesture");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(layer_proc), hInstance: inst.into(), lpszClassName: class, ..Default::default() });
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, class, w!(""), WS_CHILD, 0, 0, w, h, Some(root), None, Some(inst.into()), None).ok()?;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top row first
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut mem = std::ptr::null_mut();
            let Ok(dib) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut mem, None, 0) else {
                let _ = DestroyWindow(hwnd);
                return None;
            };
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, dib.into());
            Some(Layer { hwnd, dc, dib, old, bits: mem as *mut u32, w, h })
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    /// Puts the picture on screen (`dirty`: only that part changed).
    fn update(&self, dirty: Option<RECT>) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (size, from) = (SIZE { cx: self.w, cy: self.h }, POINT::default());
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &from,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty.as_ref().map_or(std::ptr::null(), |r| r),
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindowIndirect(self.hwnd, &info);
        }
    }

    /// Shows it above everything in the window, its corner at (x, y) on the screen.
    fn show(&self, root: HWND, x: i32, y: i32) {
        self.update(None);
        let mut p = POINT { x, y };
        unsafe {
            let _ = ScreenToClient(root, &mut p);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), p.x, p.y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// Adds a stroke from `a` to `b` (px in the picture).
    fn line(&mut self, a: (f32, f32), b: (f32, f32), scale: f32) {
        let (line, edge) = (LINE_R * scale, EDGE_R * scale);
        let pad = edge + 1.;
        let l = ((a.0.min(b.0) - pad).floor() as i32).max(0);
        let t = ((a.1.min(b.1) - pad).floor() as i32).max(0);
        let r = ((a.0.max(b.0) + pad).ceil() as i32).min(self.w);
        let bt = ((a.1.max(b.1) + pad).ceil() as i32).min(self.h);
        if l >= r || t >= bt {
            return;
        }
        let w = self.w;
        let px = self.pixels();
        for y in t..bt {
            for x in l..r {
                let d = distance((x as f32 + 0.5, y as f32 + 0.5), a, b);
                let new = shade((line - d + 0.5).clamp(0., 1.), (edge - d + 0.5).clamp(0., 1.));
                let p = &mut px[(y * w + x) as usize];
                *p = lighter(*p, new);
            }
        }
        self.update(Some(RECT { left: l, top: t, right: r, bottom: bt }));
    }

    /// The name of what will happen, on a dark pill.
    fn name(root: HWND, text: &str, scale: f32) -> Option<Layer> {
        let px = |v: f32| (v * scale).round() as i32;
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(
                -px(16.), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Malgun Gothic"),
            );
            let probe = CreateCompatibleDC(None);
            let old = SelectObject(probe, font.into());
            let mut r = RECT::default();
            DrawTextW(probe, &mut wide, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(probe, old);
            let _ = DeleteDC(probe);
            let (w, h) = (r.right + px(36.), r.bottom + px(18.));
            let layer = Layer::new(root, w, h);
            if let Some(mut layer) = layer {
                // GDI leaves alpha alone: white on black first, its brightness is the coverage
                let old = SelectObject(layer.dc, font.into());
                SetBkMode(layer.dc, TRANSPARENT);
                SetTextColor(layer.dc, COLORREF(0xffffff));
                let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
                DrawTextW(layer.dc, &mut wide, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                let _ = GdiFlush();
                SelectObject(layer.dc, old);
                let _ = DeleteObject(font.into());
                for (i, p) in layer.pixels().iter_mut().enumerate() {
                    let (x, y) = (i as i32 % w, i as i32 / w);
                    *p = pill((*p >> 8 & 0xff) as f32 / 255., crate::curtain::coverage(x, y, w, h, h / 2));
                }
                return Some(layer);
            }
            let _ = DeleteObject(font.into());
            None
        }
    }
}

/// From a point to the line `a`–`b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0. { 0. } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0., 1.) };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// The line over its dark edge, premultiplied.
fn shade(line: f32, edge: f32) -> u32 {
    let a = line + edge * EDGE_ALPHA * (1. - line);
    let c = |shift: u32| ((LINE >> shift & 0xff) as f32 * line).round() as u32;
    ((a * 255.).round() as u32) << 24 | c(16) << 16 | c(8) << 8 | c(0)
}

/// Channel by channel the larger: joints of a stroke don't get darker or show the edge.
fn lighter(a: u32, b: u32) -> u32 {
    [0, 8, 16, 24].iter().map(|s| (a >> s & 0xff).max(b >> s & 0xff) << s).sum()
}

/// White text (`text`: coverage) on the pill (`cover`), premultiplied.
fn pill(text: f32, cover: f32) -> u32 {
    const BACK: f32 = 0x34 as f32;
    let a = (0.95 + 0.05 * text) * cover;
    let v = ((BACK * 0.95 * (1. - text) + 255. * text) * cover).round() as u32;
    ((a * 255.).round() as u32) << 24 | v << 16 | v << 8 | v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_a_stroke() {
        assert_eq!(distance((5., 3.), (0., 0.), (10., 0.)), 3.);
        assert_eq!(distance((13., 4.), (0., 0.), (10., 0.)), 5.);
        assert_eq!(distance((3., 4.), (0., 0.), (0., 0.)), 5.);
    }

    #[test]
    fn colors_stay_premultiplied() {
        for i in 0..=10 {
            for j in 0..=10 {
                let (x, y) = (i as f32 / 10., j as f32 / 10.);
                for p in [shade(x, y), pill(x, y)] {
                    let a = p >> 24;
                    assert!((p >> 16 & 0xff) <= a + 1 && (p >> 8 & 0xff) <= a + 1 && (p & 0xff) <= a + 1, "{p:08x}");
                }
            }
        }
        assert_eq!(lighter(0xff102030, 0x80401020), 0xff402030);
    }
}
