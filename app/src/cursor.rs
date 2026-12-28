//! Feeds the pointer's place in the main window to the chrome, for compact mode's auto-hide
//! (docs/Plans/2026-12-13_compact-autohide_spec.md). Mouse enter/leave events alone can't be
//! trusted: the page is another window, and a pointer that moves straight from a panel into it
//! (or out to another app) can leave a hover stuck on. The same goes for "the user went to
//! another app" and "the user clicked the page": the page's window may hold the keyboard already,
//! and then neither tells the main window anything. So all of it is read here, and the rules are
//! in `lepton::pointer`.

use crate::events::WinId;
#[cfg(windows)]
use crate::events::{push_win, Ev};
#[cfg(windows)]
use lepton::pointer::{Pointer, Seen, Told};
#[cfg(windows)]
use slint::ComponentHandle;

/// How often the pointer is read.
#[cfg(windows)]
const EVERY: std::time::Duration = std::time::Duration::from_millis(40);

#[cfg(windows)]
struct Watched {
    ui: slint::Weak<crate::MainWindow>,
    win: WinId,
    pointer: Pointer,
    told: Option<Told>,
}

#[cfg(windows)]
thread_local! {
    static TIMER: slint::Timer = slint::Timer::default();
    static WINDOWS: std::cell::RefCell<Vec<Watched>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Starts feeding `Bridge.cursor-*`. Test runs on another desktop read a file the smoke test
/// writes (`LEPTON_TEST_CURSOR`, see [`from_file`]) instead of the user's mouse; with no file
/// they keep the old hover-event way.
pub fn start(ui: &crate::MainWindow, win: WinId) {
    #[cfg(windows)]
    {
        let test = crate::platform::test_desktop().is_some();
        let file = test.then(|| std::env::var_os("LEPTON_TEST_CURSOR").map(std::path::PathBuf::from)).flatten();
        if test && file.is_none() {
            return;
        }
        ui.global::<crate::Bridge>().set_cursor_live(true);
        let first = WINDOWS.with(|list| {
            let mut list = list.borrow_mut();
            let was_empty = list.is_empty();
            list.push(Watched { ui: ui.as_weak(), win, pointer: Pointer::default(), told: None });
            was_empty
        });
        if !first {
            return;
        }
        TIMER.with(|t| {
            t.start(slint::TimerMode::Repeated, EVERY, move || {
                // whether a button is held or was tapped: asked once for all windows (asking
                // clears the "tapped" bit)
                let buttons = if file.is_none() { buttons() } else { (false, false) };
                WINDOWS.with(|list| {
                    list.borrow_mut().retain_mut(|w| {
                        let Some(ui) = w.ui.upgrade() else { return false };
                        let (seen, page) = match &file {
                            Some(f) => from_file(f),
                            None => real(&ui, buttons),
                        };
                        w.tell(&ui, seen, page);
                        true
                    });
                });
            });
        });
    }
    #[cfg(not(windows))]
    let _ = (ui, win);
}

#[cfg(windows)]
impl Watched {
    fn tell(&mut self, ui: &crate::MainWindow, seen: Seen, page: bool) {
        let now = self.pointer.step(seen);
        if now.left {
            push_win(self.win, Ev::LeftFront);
        }
        if now.pressed && page {
            push_win(self.win, Ev::PagePress(seen.at.0 as f32, seen.at.1 as f32));
        }
        if self.told != Some(now) {
            self.told = Some(now);
            let b = ui.global::<crate::Bridge>();
            b.set_cursor_in(now.inside);
            b.set_cursor_x(now.at.0 as f32);
            b.set_cursor_y(now.at.1 as f32);
            b.set_cursor_down(now.down);
            b.set_cursor_moves(now.moves);
        }
    }
}

/// (held, pressed since the last call)
#[cfg(windows)]
fn buttons() -> (bool, bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
    let s = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|k| unsafe { GetAsyncKeyState(k.0 as i32) } as u16);
    let held = s.iter().any(|v| v & 0x8000 != 0);
    (held, !held && s.iter().any(|v| v & 1 != 0))
}

/// The user's mouse, and whether it is on a page (another window inside ours; panels and menus
/// over the page are cut out of it, so they are the main window itself).
#[cfg(windows)]
fn real(ui: &crate::MainWindow, (down, tapped): (bool, bool)) -> (Seen, bool) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, GetForegroundWindow, WindowFromPoint, GA_ROOT};
    let Some(main) = crate::platform::main_hwnd(ui.window()) else { return Default::default() };
    let mut seen = Seen { down, tapped, ..Default::default() };
    let mut p = POINT::default();
    let page;
    unsafe {
        let front = GetForegroundWindow();
        seen.front = !front.is_invalid() && GetAncestor(front, GA_ROOT) == main;
        if GetCursorPos(&mut p).is_err() {
            return (seen, false);
        }
        seen.screen = (p.x, p.y);
        let under = WindowFromPoint(p);
        seen.over = !under.is_invalid() && GetAncestor(under, GA_ROOT) == main;
        page = seen.over && under != main;
        let _ = ScreenToClient(main, &mut p);
    }
    let s = ui.window().scale_factor();
    seen.at = ((p.x as f32 / s).round() as i32, (p.y as f32 / s).round() as i32);
    (seen, page)
}

/// `x,y` in window px, then any of `covered` (under another app's window), `away` (another app
/// is in front), `down` (a button is held), `page` (on the page, not the chrome); or `out`.
#[cfg(windows)]
fn from_file(f: &std::path::Path) -> (Seen, bool) {
    let text = std::fs::read_to_string(f).unwrap_or_default();
    let mut words = text.split_whitespace();
    let at = words.next().and_then(|v| v.split_once(',')).and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    let words: Vec<&str> = words.collect();
    let has = |w| words.contains(&w);
    let seen = Seen {
        over: at.is_some() && !has("covered"),
        at: at.unwrap_or_default(),
        screen: at.unwrap_or((i32::MIN / 2, 0)),
        front: !has("away"),
        down: has("down"),
        tapped: false,
    };
    (seen, has("page"))
}
