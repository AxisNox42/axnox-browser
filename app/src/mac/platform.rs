//! Small macOS helpers: window handle, opening folders, the Edit menu. Same surface as the
//! Windows `platform.rs`.
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{msg_send, sel, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use std::path::PathBuf;
use std::ptr::NonNull;

/// The native window: `.0` the NSWindow, `.1` its content NSView (pages are put in there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hwnd(pub isize, pub isize);

/// The native window of a Slint window (through its winit window).
pub fn main_hwnd(w: &slint::Window) -> Option<Hwnd> {
    use slint::winit_030::WinitWindowAccessor;
    w.with_winit_window(|ww| {
        let RawWindowHandle::AppKit(h) = ww.window_handle().ok()?.as_raw() else { return None };
        let view = h.ns_view.as_ptr() as *mut AnyObject;
        let window: *mut AnyObject = unsafe { msg_send![view, window] };
        (!window.is_null()).then_some(Hwnd(window as isize, view as isize))
    })
    .flatten()
}

/// Where the window's client area starts on screen (physical px).
pub fn client_origin(w: &slint::Window) -> Option<(i32, i32)> {
    use slint::winit_030::WinitWindowAccessor;
    w.with_winit_window(|ww| ww.inner_position().ok().map(|p| (p.x, p.y))).flatten()
}

/// Runs `f` once the native window exists (winit creates it after the event loop starts).
pub fn when_window_ready(w: slint::Weak<crate::MainWindow>, f: impl FnOnce(Hwnd) + 'static) {
    fn attempt(w: slint::Weak<crate::MainWindow>, f: Box<dyn FnOnce(Hwnd)>, left: u32) {
        let Some(ui) = w.upgrade() else { return };
        use slint::ComponentHandle;
        match main_hwnd(ui.window()) {
            Some(h) => {
                add_edit_menu();
                f(h)
            }
            None if left > 0 => {
                slint::Timer::single_shot(lepton::tuning::WINDOW_POLL, move || attempt(w, f, left - 1))
            }
            None => crate::log::line("native window never appeared"),
        }
    }
    attempt(w, Box::new(f), lepton::tuning::WINDOW_POLLS);
}

fn obj(h: isize) -> *mut AnyObject {
    h as *mut AnyObject
}

/// Restores a minimized window and puts the app in front.
pub fn bring_to_front(h: Hwnd) {
    let nil: *mut AnyObject = std::ptr::null_mut();
    unsafe {
        if is_minimized(h) {
            let _: () = msg_send![obj(h.0), deminiaturize: nil];
        }
        let _: () = msg_send![obj(h.0), makeKeyAndOrderFront: nil];
    }
    if let Some(mtm) = MainThreadMarker::new() {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }
}

pub fn is_minimized(h: Hwnd) -> bool {
    unsafe { msg_send![obj(h.0), isMiniaturized] }
}

/// The title bar follows the window's dark appearance (set when the window is made).
pub fn style_title_bar(_h: Hwnd, _bg: (u8, u8, u8)) {}

pub fn open_folder(dir: Option<PathBuf>) {
    let Some(dir) = dir else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::process::Command::new("open").arg(dir).spawn();
}

/// Opens a file with its default app.
pub fn open_file(path: &std::path::Path) {
    let _ = std::process::Command::new("open").arg(path).spawn();
}

/// Windows opens the page's find bar with a key press; WebKit has none to open this way.
#[allow(dead_code)]
pub fn send_ctrl_key(_key: u8) {}

/// Smoke tests on another virtual desktop are Windows-only.
pub fn test_desktop() -> Option<()> {
    None
}

pub fn to_test_desktop(_h: Hwnd, _place: bool) {}

/// The content view of a window, as a parent wry can put pages in.
pub struct Parent(pub Hwnd);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = NonNull::new(self.0 .1 as *mut std::ffi::c_void).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(view));
        // SAFETY: the main window outlives every page created with it.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

/// winit's menu bar has only the app menu. Without an Edit menu macOS sends no Cmd+C / Cmd+V /
/// Cmd+A / Cmd+Z to web pages, so text fields could not copy or paste. Added once.
fn add_edit_menu() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let Some(bar) = app.mainMenu() else { return };
    let item = |title: &str, action: Option<Sel>, key: &str| -> Retained<NSMenuItem> {
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str(title),
                action,
                &NSString::from_str(key),
            )
        }
    };
    let edit = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str("편집"));
    edit.addItem(&item("실행 취소", Some(sel!(undo:)), "z"));
    let redo = item("다시 실행", Some(sel!(redo:)), "Z");
    edit.addItem(&redo);
    edit.addItem(&NSMenuItem::separatorItem(mtm));
    edit.addItem(&item("잘라내기", Some(sel!(cut:)), "x"));
    edit.addItem(&item("복사", Some(sel!(copy:)), "c"));
    edit.addItem(&item("붙여넣기", Some(sel!(paste:)), "v"));
    edit.addItem(&item("모두 선택", Some(sel!(selectAll:)), "a"));
    let top = item("편집", None, "");
    top.setSubmenu(Some(&edit));
    bar.addItem(&top);
}
