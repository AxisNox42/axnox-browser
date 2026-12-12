//! Feeds the pointer's place in the main window to the chrome, for compact mode's auto-hide
//! (docs/Plans/2026-12-13_compact-autohide_spec.md). Mouse enter/leave events alone can't be
//! trusted: the page is another window, and a pointer that moves straight from a panel into it
//! (or out to another app) can leave a hover stuck on.

use slint::ComponentHandle;

/// How often the pointer is read.
const EVERY: std::time::Duration = std::time::Duration::from_millis(40);

thread_local! {
    static TIMER: slint::Timer = slint::Timer::default();
}

/// Starts feeding `Bridge.cursor-*`. Test runs on another desktop read a file the smoke test
/// writes (`LEPTON_TEST_CURSOR`: `x,y` in window px, or `out`) instead of the user's mouse; with
/// no file they keep the old hover-event way.
pub fn start(ui: &crate::MainWindow) {
    #[cfg(windows)]
    {
        let test = crate::platform::test_desktop().is_some();
        let file = test.then(|| std::env::var_os("LEPTON_TEST_CURSOR").map(std::path::PathBuf::from)).flatten();
        if test && file.is_none() {
            return;
        }
        ui.global::<crate::Bridge>().set_cursor_live(true);
        let w = ui.as_weak();
        let last = std::cell::Cell::new((false, i32::MIN, i32::MIN));
        TIMER.with(|t| {
            t.start(slint::TimerMode::Repeated, EVERY, move || {
                let Some(ui) = w.upgrade() else { return };
                let now = match &file {
                    Some(f) => from_file(f),
                    None => real(&ui),
                };
                if now != last.get() {
                    last.set(now);
                    let b = ui.global::<crate::Bridge>();
                    b.set_cursor_in(now.0);
                    b.set_cursor_x(now.1 as f32);
                    b.set_cursor_y(now.2 as f32);
                }
            });
        });
    }
    #[cfg(not(windows))]
    let _ = ui;
}

/// Inside the window (over the chrome or a page, not under another app's window), and where
/// in logical px.
#[cfg(windows)]
fn real(ui: &crate::MainWindow) -> (bool, i32, i32) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, WindowFromPoint, GA_ROOT};
    let Some(main) = crate::platform::main_hwnd(ui.window()) else { return (false, 0, 0) };
    let mut p = POINT::default();
    unsafe {
        if GetCursorPos(&mut p).is_err() {
            return (false, 0, 0);
        }
        let under = WindowFromPoint(p);
        if under.is_invalid() || GetAncestor(under, GA_ROOT) != main {
            return (false, 0, 0);
        }
        let _ = ScreenToClient(main, &mut p);
    }
    let s = ui.window().scale_factor();
    (true, (p.x as f32 / s).round() as i32, (p.y as f32 / s).round() as i32)
}

#[cfg(windows)]
fn from_file(f: &std::path::Path) -> (bool, i32, i32) {
    let text = std::fs::read_to_string(f).unwrap_or_default();
    let mut it = text.trim().split(',').map(|v| v.trim().parse::<i32>());
    match (it.next(), it.next()) {
        (Some(Ok(x)), Some(Ok(y))) => (true, x, y),
        _ => (false, 0, 0),
    }
}
