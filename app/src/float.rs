//! Floating windows: a tab's page moved into a small window of its own (`FloatWindow`).
//! Plain floating windows are owned by the main window (always above it, hidden with it);
//! picture-in-picture windows are top-most and stay when the main window is minimized.
use crate::events::{push, Ev, FloatCmd};
use crate::FloatWindow;
use lepton::split::Rect;
use lepton::tabs::TabId;
use lepton::tuning::{FLOAT_PART, PIP_MARGIN, PIP_SIZE, WINDOW_POLL, WINDOW_POLLS};
use slint::ComponentHandle;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowLongPtrW, GetWindowRect, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    GWLP_HWNDPARENT, GWL_EXSTYLE, HTCAPTION, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    WM_NCLBUTTONDOWN, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

/// Space left around the page so the window edges stay grabbable (physical px are this × scale).
pub const INSET: f32 = 4.0;

/// A new floating window: a part of the page area, in the middle.
pub fn default_rect(area: Rect) -> Rect {
    let (w, h) = (area.w * FLOAT_PART, area.h * FLOAT_PART);
    Rect { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h }
}

/// A new picture-in-picture window: in the bottom right of the work area.
pub fn pip_default_rect(work: Rect) -> Rect {
    let (w, h) = PIP_SIZE;
    Rect { x: work.x + work.w - w - PIP_MARGIN, y: work.y + work.h - h - PIP_MARGIN, w, h }
}

/// The work area (screen minus taskbar) of the monitor `h` is on, in logical px.
pub fn work_area(h: HWND, scale: f32) -> Rect {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(m, &mut mi);
    }
    let r = mi.rcWork;
    let l = |v: i32| v as f32 / scale;
    Rect { x: l(r.left), y: l(r.top), w: l(r.right - r.left), h: l(r.bottom - r.top) }
}

/// Is the primary mouse button held right now?
fn mouse_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    let vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000) != 0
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
        ui.set_app_icon(crate::app_icon::image());
        ui.on_start_move(move || push(Ev::FloatCmd(tab, FloatCmd::Move)));
        ui.on_start_resize(move |edge| push(Ev::FloatCmd(tab, FloatCmd::Resize(edge))));
        ui.on_dock(move || push(Ev::FloatCmd(tab, FloatCmd::Dock)));
        ui.on_close_float(move || push(Ev::FloatCmd(tab, FloatCmd::Close)));
        ui.on_activated(move || push(Ev::FloatCmd(tab, FloatCmd::Raise)));
        ui.window().on_close_requested(move || {
            push(Ev::FloatCmd(tab, FloatCmd::Close));
            slint::CloseRequestResponse::KeepWindowShown
        });
        {
            use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
            ui.window().on_winit_window_event(move |_, ev| {
                if matches!(ev, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                    push(Ev::FloatCmd(tab, FloatCmd::Moved));
                }
                EventResult::Propagate
            });
        }
        Ok(FloatWin { ui, pip })
    }

    /// Pushes `FloatCmd::Ready` once the native window exists.
    pub fn when_ready(&self, tab: TabId) {
        fn attempt(w: slint::Weak<FloatWindow>, tab: TabId, left: u32) {
            let Some(ui) = w.upgrade() else { return };
            if let Some(h) = crate::platform::main_hwnd(ui.window()) {
                crate::platform::to_test_desktop(h, false);
                push(Ev::FloatCmd(tab, FloatCmd::Ready));
            } else if left > 0 {
                slint::Timer::single_shot(WINDOW_POLL, move || attempt(w, tab, left - 1));
            }
        }
        attempt(self.ui.as_weak(), tab, WINDOW_POLLS);
    }

    pub fn hwnd(&self) -> Option<HWND> {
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
        let h = self.hwnd()?;
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.ok()?;
        Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
    }

    /// Where the page goes inside the window (client, physical px).
    pub fn page_px(&self) -> Option<(i32, i32, i32, i32)> {
        let h = self.hwnd()?;
        let mut r = RECT::default();
        unsafe { GetClientRect(h, &mut r) }.ok()?;
        let s = self.scale();
        let i = (INSET * s).round() as i32;
        let top = if self.pip { i } else { (self.ui.get_header_h() * s).round() as i32 };
        Some((i, top, r.right - 2 * i, r.bottom - top - i))
    }

    /// Floating: owned by `main`, kept off the taskbar. PIP: no owner, top-most.
    pub fn attach(&self, main: HWND) {
        let Some(h) = self.hwnd() else { return };
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (ex & !(WS_EX_APPWINDOW.0 as isize)) | WS_EX_TOOLWINDOW.0 as isize);
            if self.pip {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else {
                SetWindowLongPtrW(h, GWLP_HWNDPARENT, main.0 as isize);
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Lets Windows move the window with the mouse (the button is already down).
    pub fn start_drag(&self, edge: Option<i32>) {
        let Some(h) = self.hwnd() else { return };
        // the request may arrive late (page messages are async): with the button already up,
        // Windows' move loop would wait for a release that never comes
        if !mouse_down() {
            return;
        }
        // HTLEFT 10, HTRIGHT 11, HTTOP 12, HTTOPLEFT 13, HTTOPRIGHT 14, HTBOTTOM 15, HTBOTTOMLEFT 16, HTBOTTOMRIGHT 17
        let ht = match edge {
            None => HTCAPTION,
            Some(e) => [0, 10, 11, 12, 13, 14, 15, 16, 17].get(e as usize).copied().unwrap_or(HTCAPTION),
        };
        unsafe {
            let _ = ReleaseCapture();
            SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(ht as usize)), Some(LPARAM(0)));
        }
    }

    pub fn front(&self) {
        if crate::platform::test_desktop().is_some() {
            return; // never switch the user's desktop during a test
        }
        if let Some(h) = self.hwnd() {
            unsafe {
                let _ = SetForegroundWindow(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rect_is_45_percent() {
        assert_eq!(default_rect(Rect { x: 0., y: 0., w: 1000., h: 600. }), Rect { x: 275., y: 165., w: 450., h: 270. });
    }

    #[test]
    fn pip_default_rect_bottom_right() {
        assert_eq!(pip_default_rect(Rect { x: 0., y: 0., w: 1920., h: 1040. }), Rect { x: 1424., y: 754., w: 480., h: 270. });
    }
}
