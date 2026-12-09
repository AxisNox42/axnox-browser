//! Floating windows and picture-in-picture on macOS: the page (a WKWebView) moves into its
//! own borderless Slint window (wry `reparent`), as on Windows. PIP stays on top through the
//! window's `always-on-top`. Resizing by the edges is left to the window itself (winit can't
//! start a resize drag on macOS).
use crate::events::{push, Ev};
use crate::platform::Hwnd;
use crate::FloatWindow;
use axnox_browser::split::Rect;
use axnox_browser::tabs::TabId;
use slint::winit_030::WinitWindowAccessor;
use slint::ComponentHandle;

pub const INSET: f32 = 4.0;
pub const MIN_W: f32 = 200.0;
pub const MIN_H: f32 = 120.0;

/// A new floating window: 45% of the page area, in the middle.
pub fn default_rect(area: Rect) -> Rect {
    let (w, h) = (area.w * 0.45, area.h * 0.45);
    Rect { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h }
}

/// A new picture-in-picture window: 480×270 in the bottom right of the work area, 16 px in.
pub fn pip_default_rect(work: Rect) -> Rect {
    Rect { x: work.x + work.w - 480.0 - 16.0, y: work.y + work.h - 270.0 - 16.0, w: 480.0, h: 270.0 }
}

/// The screen of `h` without the menu bar and Dock, in points (= logical px), top-left origin.
pub fn work_area(h: Hwnd, _scale: f32) -> Rect {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSRect;
    let fallback = Rect { x: 0., y: 0., w: 1280., h: 800. };
    unsafe {
        let win = h.0 as *mut AnyObject;
        if win.is_null() {
            return fallback;
        }
        let screen: *mut AnyObject = msg_send![win, screen];
        let screens: *mut AnyObject = msg_send![objc2::class!(NSScreen), screens];
        if screen.is_null() || screens.is_null() {
            return fallback;
        }
        let primary: *mut AnyObject = msg_send![screens, firstObject];
        if primary.is_null() {
            return fallback;
        }
        let vf: NSRect = msg_send![screen, visibleFrame];
        let pf: NSRect = msg_send![primary, frame];
        // Cocoa counts y up from the bottom of the primary screen
        let top = pf.size.height - (vf.origin.y + vf.size.height);
        Rect { x: vf.origin.x as f32, y: top as f32, w: vf.size.width as f32, h: vf.size.height as f32 }
    }
}

pub struct FloatWin {
    pub ui: FloatWindow,
    pub pip: bool,
}

impl FloatWin {
    pub fn open(tab: TabId, title: &str, pip: bool) -> Result<FloatWin, String> {
        let ui = FloatWindow::new().map_err(|e| format!("떠 있는 창을 만들지 못했습니다: {e}"))?;
        ui.set_page_title(title.into());
        ui.set_header(!pip);
        ui.on_start_move(move || push(Ev::FloatCmd(tab, "move".into())));
        ui.on_start_resize(move |edge| push(Ev::FloatCmd(tab, format!("resize:{edge}"))));
        ui.on_dock(move || push(Ev::FloatCmd(tab, "dock".into())));
        ui.on_close_float(move || push(Ev::FloatCmd(tab, "close".into())));
        ui.on_activated(move || push(Ev::FloatCmd(tab, "raise".into())));
        ui.window().on_close_requested(move || {
            push(Ev::FloatCmd(tab, "close".into()));
            slint::CloseRequestResponse::KeepWindowShown
        });
        {
            use slint::winit_030::{winit::event::WindowEvent, EventResult};
            ui.window().on_winit_window_event(move |_, ev| {
                if matches!(ev, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                    push(Ev::FloatCmd(tab, "moved".into()));
                }
                EventResult::Propagate
            });
        }
        Ok(FloatWin { ui, pip })
    }

    /// Pushes `FloatCmd(tab, "ready")` once the native window exists.
    pub fn when_ready(&self, tab: TabId) {
        fn attempt(w: slint::Weak<FloatWindow>, tab: TabId, left: u32) {
            let Some(ui) = w.upgrade() else { return };
            if crate::platform::main_hwnd(ui.window()).is_some() {
                push(Ev::FloatCmd(tab, "ready".into()));
            } else if left > 0 {
                slint::Timer::single_shot(std::time::Duration::from_millis(20), move || attempt(w, tab, left - 1));
            }
        }
        attempt(self.ui.as_weak(), tab, 100);
    }

    pub fn hwnd(&self) -> Option<Hwnd> {
        crate::platform::main_hwnd(self.ui.window())
    }

    pub fn scale(&self) -> f32 {
        self.ui.window().scale_factor()
    }

    /// Places the window (screen, physical px).
    pub fn set_rect_px(&self, x: i32, y: i32, w: i32, h: i32) {
        let win = self.ui.window();
        win.set_position(slint::PhysicalPosition::new(x, y));
        win.set_size(slint::PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    }

    /// The window on screen (physical px).
    pub fn rect_px(&self) -> Option<(i32, i32, i32, i32)> {
        self.ui.window().with_winit_window(|w| {
            let p = w.outer_position().ok()?;
            let s = w.outer_size();
            Some((p.x, p.y, s.width as i32, s.height as i32))
        })?
    }

    /// Where the page goes inside the window (client, physical px).
    pub fn page_px(&self) -> Option<(i32, i32, i32, i32)> {
        let (cw, ch) = self.ui.window().with_winit_window(|w| {
            let s = w.inner_size();
            (s.width as i32, s.height as i32)
        })?;
        let s = self.scale();
        let i = (INSET * s).round() as i32;
        let top = if self.pip { i } else { (self.ui.get_header_h() * s).round() as i32 };
        Some((i, top, cw - 2 * i, ch - top - i))
    }

    /// Nothing to do: PIP is on top through `always-on-top`, a floating window is a normal window.
    pub fn attach(&self, _main: Hwnd) {}

    /// Moves the window with the mouse (the button is already down).
    pub fn start_drag(&self, edge: Option<i32>) {
        use slint::winit_030::winit::window::ResizeDirection as D;
        self.ui.window().with_winit_window(|w| {
            let _ = match edge {
                None => w.drag_window(),
                Some(e) => {
                    let d = match e {
                        1 => D::West,
                        2 => D::East,
                        3 => D::North,
                        4 => D::NorthWest,
                        5 => D::NorthEast,
                        6 => D::South,
                        7 => D::SouthWest,
                        _ => D::SouthEast,
                    };
                    w.drag_resize_window(d)
                }
            };
        });
    }

    pub fn front(&self) {
        self.ui.window().with_winit_window(|w| w.focus_window());
    }
}
