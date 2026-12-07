//! Small Windows helpers: window handle, dark title bar, opening folders, key presses.
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The Win32 handle of a Slint window (through its winit window).
pub fn main_hwnd(w: &slint::Window) -> Option<HWND> {
    use slint::winit_030::WinitWindowAccessor;
    // On Windows a winit WindowId is the HWND.
    let id: Option<u64> = w.with_winit_window(|ww| ww.id().into());
    id.map(|h| HWND(h as usize as *mut _))
}

/// Runs `f` once the native window exists (winit creates it after the event loop starts).
pub fn when_window_ready(w: slint::Weak<crate::MainWindow>, f: impl FnOnce(HWND) + 'static) {
    fn attempt(w: slint::Weak<crate::MainWindow>, f: Box<dyn FnOnce(HWND)>, left: u32) {
        let Some(ui) = w.upgrade() else { return };
        use slint::ComponentHandle;
        match main_hwnd(ui.window()) {
            Some(h) => f(h),
            None if left > 0 => {
                slint::Timer::single_shot(std::time::Duration::from_millis(20), move || attempt(w, f, left - 1))
            }
            None => crate::log::line("native window never appeared"),
        }
    }
    attempt(w, Box::new(f), 250);
}

pub fn is_minimized(h: HWND) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(h).as_bool() }
}

/// Dark native title bar in the theme's background colour.
pub fn style_title_bar(h: HWND, bg: (u8, u8, u8)) {
    unsafe {
        let on: i32 = 1;
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let c = COLORREF(bg.0 as u32 | (bg.1 as u32) << 8 | (bg.2 as u32) << 16);
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &c as *const _ as _, 4);
    }
}

pub fn open_folder(dir: Option<PathBuf>) {
    let Some(dir) = dir else { return };
    let _ = std::fs::create_dir_all(&dir);
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(dir.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Opens a file with its default app (e.g. a .txt in Notepad).
pub fn open_file(path: &std::path::Path) {
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(path.as_os_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Presses Ctrl+<key> for the focused window (used to open the page's own find bar).
pub fn send_ctrl_key(key: u8) {
    let ev = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    let k = VIRTUAL_KEY(key as u16);
    let inputs = [ev(VK_CONTROL, false), ev(k, false), ev(k, true), ev(VK_CONTROL, true)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// A plain Win32 window handle that wry can take as a parent.
pub struct Parent(pub HWND);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = NonZeroIsize::new(self.0 .0 as isize).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(h));
        // SAFETY: the main window outlives every page created with it.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}
