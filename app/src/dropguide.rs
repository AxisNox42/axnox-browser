//! The drop guide: a see-through box over the page that shows where a dragged tab will go.
//! Pages are native windows, so the Slint chrome can't draw over them; this is a small
//! layered window of its own (click-through, never activated), owned by the main window.
use std::cell::Cell;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, CreateSolidBrush, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, HWND_TOP,
    LWA_ALPHA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

thread_local! {
    static GUIDE: Cell<Option<HWND>> = const { Cell::new(None) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn guide(owner: HWND) -> Option<HWND> {
    if let Some(h) = GUIDE.get() {
        return Some(h);
    }
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let class = w!("AxNoxDropGuide");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst.into(),
            lpszClassName: class,
            // light grey: reads on dark and light pages alike once see-through
            hbrBackground: HBRUSH(CreateSolidBrush(COLORREF(0x00D8D8D8)).0),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let ex = WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0);
        let h = CreateWindowExW(ex, class, w!(""), WS_POPUP, 0, 0, 1, 1, Some(owner), None, Some(inst.into()), None).ok()?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 70, LWA_ALPHA);
        crate::platform::to_test_desktop(h, false);
        GUIDE.set(Some(h));
        Some(h)
    }
}

/// Shows the guide over `owner`'s client area at (x, y, w, h) physical pixels.
pub fn show(owner: HWND, x: i32, y: i32, w: i32, h: i32) {
    let Some(g) = guide(owner) else { return };
    let mut p = POINT { x, y };
    unsafe {
        let _ = ClientToScreen(owner, &mut p);
        let _ = SetWindowPos(g, Some(HWND_TOP), p.x, p.y, w.max(1), h.max(1), SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

pub fn hide() {
    if let Some(g) = GUIDE.get() {
        unsafe {
            let _ = ShowWindow(g, SW_HIDE);
        }
    }
}
