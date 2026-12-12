//! Our own window frame on Windows: the system title bar is turned off (`no-frame`) and the
//! chrome draws a thin one (`TitleBar` in parts.slint). This wires its buttons, moving and
//! resizing to the window.

use crate::MainWindow;
use slint::ComponentHandle;

pub const CUSTOM: bool = cfg!(windows);

pub fn connect(ui: &MainWindow) {
    ui.set_custom_frame(CUSTOM);
    if !CUSTOM {
        return;
    }
    let br = ui.global::<crate::Bridge>();
    let w = ui.as_weak();
    // a second press on the title bar soon after the first (and close to it) maximizes
    let last = std::cell::Cell::new(None::<(std::time::Instant, (i32, i32))>);
    br.on_win_drag(move || {
        let Some(ui) = w.upgrade() else { return };
        let now = std::time::Instant::now();
        let at = cursor();
        if let Some((t, p)) = last.take() {
            if now - t < double_click_time() && (p.0 - at.0).abs() <= 4 && (p.1 - at.1).abs() <= 4 {
                ui.window().set_maximized(!ui.window().is_maximized());
                return;
            }
        }
        last.set(Some((now, at)));
        use slint::winit_030::WinitWindowAccessor;
        ui.window().with_winit_window(|ww| {
            let _ = ww.drag_window();
        });
    });
    let w = ui.as_weak();
    br.on_win_min(move || {
        if let Some(ui) = w.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let w = ui.as_weak();
    br.on_win_max(move || {
        if let Some(ui) = w.upgrade() {
            ui.window().set_maximized(!ui.window().is_maximized());
        }
    });
    let w = ui.as_weak();
    br.on_win_close(move || {
        // the same way as the system close button, so the "still downloading" check runs
        #[cfg(windows)]
        if let Some(h) = w.upgrade().and_then(|ui| crate::platform::main_hwnd(ui.window())) {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    });
    let w = ui.as_weak();
    br.on_win_resize(move |edge| {
        use slint::winit_030::{winit::window::ResizeDirection as D, WinitWindowAccessor};
        let d = match edge {
            1 => D::West,
            2 => D::East,
            3 => D::North,
            4 => D::NorthWest,
            5 => D::NorthEast,
            6 => D::South,
            7 => D::SouthWest,
            _ => D::SouthEast,
        };
        if let Some(ui) = w.upgrade() {
            ui.window().with_winit_window(|ww| {
                let _ = ww.drag_resize_window(d);
            });
        }
    });
}

/// After the window is shown: rounded corners on Windows 11 (a frameless window is square).
pub fn shown(ui: &MainWindow) {
    #[cfg(windows)]
    if CUSTOM {
        if let Some(h) = crate::platform::main_hwnd(ui.window()) {
            use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
            unsafe {
                let v = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as _, std::mem::size_of_val(&v) as u32);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = ui;
}

#[cfg(windows)]
fn cursor() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = Default::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
#[cfg(not(windows))]
fn cursor() -> (i32, i32) {
    (0, 0)
}

#[cfg(windows)]
fn double_click_time() -> std::time::Duration {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}
#[cfg(not(windows))]
fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(500)
}
