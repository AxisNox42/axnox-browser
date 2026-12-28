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

pub type Hwnd = HWND;

/// Where the window's client area starts on screen (physical px).
pub fn client_origin(w: &slint::Window) -> Option<(i32, i32)> {
    let h = main_hwnd(w)?;
    let mut p = windows::Win32::Foundation::POINT { x: 0, y: 0 };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(h, &mut p);
    }
    Some((p.x, p.y))
}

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
                slint::Timer::single_shot(lepton::tuning::WINDOW_POLL, move || attempt(w, f, left - 1))
            }
            None => crate::log::line("native window never appeared"),
        }
    }
    attempt(w, Box::new(f), lepton::tuning::WINDOW_POLLS);
}

/// Restores a minimized window and puts it in front (allowed: the process that started us
/// called AllowSetForegroundWindow).
pub fn bring_to_front(h: HWND) {
    if test_desktop().is_some() {
        return; // never switch the user's desktop during a test
    }
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
    unsafe {
        if is_minimized(h) {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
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
#[cfg_attr(feature = "cef", allow(dead_code))]
pub fn send_ctrl_key(key: u8) {
    if test_desktop().is_some() {
        return; // real key presses would land in the user's app on their own desktop
    }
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

/// The exe that starts Lutra: `lutra.exe` even while the WebView2 stand-in
/// (`lutra-webview.exe`, next to it) runs, so the default-browser entry, shortcuts and the
/// uninstall icon keep pointing at the one that switches to the engine once it's downloaded.
pub fn launcher_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let is_alt = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("lutra-webview.exe"));
    let main = exe.with_file_name("lutra.exe");
    Some(if is_alt && main.is_file() { main } else { exe })
}

/// Smoke tests on another virtual desktop: `AXNOX_TEST_DESKTOP=<desktop GUID>` (from
/// `HKCU\...\Explorer\VirtualDesktops\VirtualDesktopIDs`). Windows lets a process move only
/// its own windows there, so the app does it itself; new windows start off screen until moved.
pub fn test_desktop() -> Option<windows::core::GUID> {
    static G: std::sync::OnceLock<Option<windows::core::GUID>> = std::sync::OnceLock::new();
    *G.get_or_init(|| {
        let s = std::env::var("AXNOX_TEST_DESKTOP").ok()?;
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten().map(windows::core::GUID::from_u128)
    })
}

/// Test runs: if a test window gets activated anyway (Windows lets any process take the
/// foreground once the user has been idle for a while), hand the foreground straight back to
/// the window the user had, so their screen never switches to the test desktop.
fn give_focus_back(h: HWND) {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, WM_ACTIVATE};
    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // WM_ACTIVATE: low word of wParam != WA_INACTIVE, lParam = the window losing activation
        if msg == WM_ACTIVATE && (w.0 & 0xffff) != 0 {
            hand_back(HWND(l.0 as _));
        }
        DefSubclassProc(h, msg, w, l)
    }
    block_activation();
    unsafe {
        let _ = SetWindowSubclass(h, Some(proc), 0x4C45_5054, 0);
        // already in front (activated when it was created): give it back before the move
        if is_ours(GetForegroundWindow()) {
            hand_back(HWND::default());
        }
    }
}

/// Test runs: refuses every activation of this thread's windows (a CBT hook), so neither the
/// app nor the engine (giving a new page focus) can bring a window to the front, even for a
/// moment. The subclass in [`give_focus_back`] stays as the fallback.
fn block_activation() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, SetWindowsHookExW, HCBT_ACTIVATE, HHOOK, WH_CBT};
    static ON: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn cbt(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code == HCBT_ACTIVATE as i32 {
            return LRESULT(1); // non-zero: the activation doesn't happen
        }
        CallNextHookEx(Some(HHOOK::default()), code, w, l)
    }
    if ON.swap(true, Ordering::Relaxed) {
        return;
    }
    match unsafe { SetWindowsHookExW(WH_CBT, Some(cbt), None, GetCurrentThreadId()) } {
        Ok(_) => crate::log::line("test desktop: window activation blocked"),
        Err(e) => crate::log::line(&format!("test desktop: couldn't block activation: {e}")),
    }
}

/// The window the user had in front when this test run started (see [`remember_user_window`]).
static USER_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Test runs: notes the user's foreground window before this process makes any window.
pub fn remember_user_window() {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    if test_desktop().is_none() {
        return;
    }
    block_activation();
    let h = unsafe { GetForegroundWindow() };
    if !is_ours(h) {
        USER_WINDOW.store(h.0 as isize, std::sync::atomic::Ordering::Relaxed);
    }
}

fn is_ours(h: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0;
    !h.is_invalid() && unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) } != 0 && pid == std::process::id()
}

/// Puts `prev` (or else the window noted at start) back in front.
fn hand_back(prev: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
    let to = if !prev.is_invalid() && !is_ours(prev) { prev } else { HWND(USER_WINDOW.load(std::sync::atomic::Ordering::Relaxed) as _) };
    if to.is_invalid() || !unsafe { IsWindow(Some(to)) }.as_bool() {
        crate::log::line("test desktop: a test window was activated and there is no window to give it back to");
        return;
    }
    let ok = unsafe { SetForegroundWindow(to) }.as_bool();
    crate::log::line(&format!("test desktop: a test window was activated, gave the foreground back ({ok})"));
}

/// Moves `h` to the test desktop (if any); `place`: then back on screen at (40, 40).
pub fn to_test_desktop(h: HWND, place: bool) {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
    let Some(g) = test_desktop() else { return };
    give_focus_back(h);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // only once the window is surely off the user's desktop does it come back on screen
        let moved = match CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL) {
            Ok(m) => match m.MoveWindowToDesktop(h, &g) {
                Ok(()) => !m.IsWindowOnCurrentVirtualDesktop(h).map(|b| b.as_bool()).unwrap_or(true),
                Err(e) => {
                    crate::log::line(&format!("test desktop: {e}"));
                    false
                }
            },
            Err(e) => {
                crate::log::line(&format!("test desktop: {e}"));
                false
            }
        };
        if !moved {
            crate::log::line("test desktop: still on the user's desktop, staying off screen");
        }
        if place && moved {
            let _ = SetWindowPos(h, None, 40, 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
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

/// The user moved the mouse or typed less than `within` ago, with a window of ours in front.
#[cfg(all(windows, feature = "cef"))]
pub fn user_busy_here(within: std::time::Duration) -> bool {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        pid == std::process::id() && GetLastInputInfo(&mut last).as_bool() && (GetTickCount().wrapping_sub(last.dwTime) as u128) < within.as_millis()
    }
}
