//! The right-click menu of a page: drawn by the chrome where the page was clicked, the
//! engine waiting meanwhile. Rows are the engine's commands (copy image, paste...) or the
//! browser's own (open beside, search, capture).
use super::*;
use crate::webview::PageMenu;
use lepton::ctxmenu::{self as cm, Nav, PageCmd, Row};
use std::rc::Rc;

/// The menu on screen.
pub(super) struct OpenMenu {
    tab: TabId,
    /// Dropped: the engine stops waiting (after running the picked command, if any).
    menu: Rc<PageMenu>,
    rows: Vec<Row>,
    opened: Instant,
    /// watches the mouse while open: a press outside the menu (on the page, which keeps
    /// the click to itself, or in another app) closes it
    _watch: slint::Timer,
}

/// Google Lens: search with the image at this address.
const LENS: &str = "https://lens.google.com/uploadbyurl?url=";

impl Browser {
    pub(super) fn page_menu(&mut self, id: TabId, menu: Rc<PageMenu>) {
        self.page_menu = None;
        let nav = self.meta.get(&id).map(|m| Nav { back: m.back, forward: m.forward }).unwrap_or_default();
        let mut target = menu.target.clone();
        target.gestures_off = self.site_gestures_off(&target.page).filter(|_| self.settings.mouse_gestures);
        target.dark_off = self.site_dark_off(&target.page);
        target.dual = self.dual_fits(id);
        let mut rows = cm::build(&target, &menu.items, nav, &self.settings.search.name, chrome::MAC);
        // splitting is set to floating windows: "beside" would open one too
        if self.mode() == SplitMode::Float {
            rows.retain(|r| !matches!(r.cmd, PageCmd::OpenRight(_)));
        }
        let Some(ui) = self.ui() else { return };
        let Some(active) = self.tabs.active() else { return };
        // the pane the page is in (logical px of the page area)
        let Some((_, r)) = panes::place(&self.board, active, self.area()).into_iter().find(|(t, _)| *t == id) else { return };
        if rows.is_empty() {
            return;
        }
        self.close_overlays();
        let s = ui.window().scale_factor();
        let x = ui.get_cx() + r.x + menu.at.0 as f32 / s;
        let y = ui.get_cy() + r.y + menu.at.1 as f32 / s;
        let br = ui.global::<Bridge>();
        let data: Vec<crate::MenuData> = rows
            .iter()
            .map(|r| crate::MenuData { label: r.label.as_str().into(), keys: r.keys.as_str().into(), gap: r.gap, off: !r.enabled, checked: r.checked })
            .collect();
        br.set_page_menu_gaps(rows.iter().filter(|r| r.gap).count() as i32);
        br.set_page_menu_rows(slint::ModelRc::new(slint::VecModel::from(data)));
        let ov = ui.global::<Overlay>();
        ov.set_page_menu_x(x);
        ov.set_page_menu_y(y);
        ov.set_page_menu_sel(-1);
        ov.set_page_menu_open(true);
        // the keys (↑ ↓ Enter Esc) go to the menu
        if let Some(p) = self.pages.get(&id) {
            p.focus_parent();
        }
        let watch = slint::Timer::default();
        watch_presses(&watch, ui.as_weak());
        self.page_menu = Some(OpenMenu { tab: id, menu, rows, opened: Instant::now(), _watch: watch });
    }

    /// A mouse button went down while the menu is open: outside it, the menu closes (inside,
    /// the menu handles the click itself).
    pub(super) fn page_menu_press(&mut self, x: f32, y: f32) {
        if self.page_menu.is_none() {
            return;
        }
        if let Some(&[hx, hy, hw, hh]) = self.holes.get("pagemenu") {
            if x >= hx && x < hx + hw && y >= hy && y < hy + hh {
                return;
            }
        }
        self.close_page_menu(false);
    }

    /// Closes the menu (the engine stops waiting). `by_page`: the page took focus, which the
    /// right-click itself does just before the menu opens.
    pub(super) fn close_page_menu(&mut self, by_page: bool) {
        if by_page && self.page_menu.as_ref().is_some_and(|m| m.opened.elapsed() < tuning::MENU_GRACE) {
            return;
        }
        self.page_menu = None;
        if let Some(ui) = self.ui() {
            ui.global::<Overlay>().set_page_menu_open(false);
        }
    }

    /// ↑ ↓ move over the rows that can be picked, Enter picks.
    pub(super) fn page_menu_key(&mut self, key: &str) {
        let (Some(m), Some(ui)) = (self.page_menu.as_ref(), self.ui()) else { return };
        let ov = ui.global::<Overlay>();
        let sel = ov.get_page_menu_sel();
        if key == "enter" {
            if sel >= 0 {
                self.page_menu_pick(sel as usize);
            }
            return;
        }
        let n = m.rows.len() as i32;
        let step = if key == "up" { -1 } else { 1 };
        let mut i = if sel < 0 && step < 0 { n } else { sel };
        for _ in 0..n {
            i = (i + step).rem_euclid(n);
            if m.rows[i as usize].enabled {
                ov.set_page_menu_sel(i);
                return;
            }
        }
    }

    pub(super) fn page_menu_pick(&mut self, row: usize) {
        let Some(open) = self.page_menu.take() else { return };
        if let Some(ui) = self.ui() {
            ui.global::<Overlay>().set_page_menu_open(false);
        }
        let Some(r) = open.rows.get(row).filter(|r| r.enabled) else { return };
        let tab = open.tab;
        match r.cmd.clone() {
            PageCmd::Engine(command) => {
                open.menu.run(command);
                // the engine runs it in the page that has the keyboard
                if let Some(p) = self.pages.get(&tab) {
                    p.focus();
                }
            }
            PageCmd::OpenTab(url) => {
                self.open_tab(&url, true, true);
            }
            PageCmd::OpenBehind(url) => {
                self.open_tab(&url, true, false);
                self.notice_short("뒤에 새 탭을 열었습니다");
            }
            PageCmd::OpenRight(url) => {
                let t = self.open_tab(&url, true, false);
                self.split_with(t, Side::Right);
            }
            PageCmd::OpenDual(url) => self.dual_open(tab, &url),
            PageCmd::OpenFloat(url) => {
                let t = self.open_tab(&url, true, false);
                self.float_tab(t, None, false);
            }
            PageCmd::Lens(src) => {
                let url = format!("{LENS}{}", url::form_urlencoded::byte_serialize(src.as_bytes()).collect::<String>());
                self.open_tab(&url, true, true);
            }
            PageCmd::Search(q) => {
                let url = self.settings.search.search_url(&q);
                self.open_tab(&url, true, true);
            }
            PageCmd::Copy(text) => {
                if !crate::clipboard::copy_text(&text) {
                    self.notice("클립보드에 복사하지 못했습니다");
                }
            }
            PageCmd::Back => {
                if let Some(p) = self.pages.get(&tab) {
                    p.back();
                }
            }
            PageCmd::Forward => {
                if let Some(p) = self.pages.get(&tab) {
                    p.forward();
                }
            }
            PageCmd::Reload => {
                if let Some(p) = self.pages.get(&tab) {
                    p.reload();
                }
            }
            PageCmd::CaptureCopy | PageCmd::CaptureSave => {
                if let Some(p) = self.pages.get(&tab) {
                    p.capture(tab, r.cmd == PageCmd::CaptureCopy);
                }
            }
            PageCmd::Pip => self.pip_tab(tab),
            PageCmd::SiteGestures => self.toggle_site_gestures(tab),
            PageCmd::SiteDark => self.toggle_site_dark(tab),
        }
        drop(open);
    }

    /// A capture of a page came back: onto the clipboard, or a PNG in the download folder.
    pub(super) fn captured(&mut self, id: TabId, png: Vec<u8>, copy: bool) {
        if png.is_empty() {
            return self.notice("화면을 캡처하지 못했습니다");
        }
        if copy {
            if crate::clipboard::copy_png(&png) {
                self.notice_short("보이는 화면을 클립보드에 복사했습니다");
            } else {
                self.notice("클립보드에 복사하지 못했습니다");
            }
            return;
        }
        let Some(dir) = self.download_dir().map(PathBuf::from) else { return self.notice("저장할 폴더를 찾지 못했습니다") };
        let host = self.tabs.get(id).map(|t| chrome::icon_key(&t.url)).filter(|h| !h.is_empty()).unwrap_or_else(|| "page".into());
        let stamp = chrono_stamp();
        let mut path = dir.join(format!("{host} {stamp}.png"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{host} {stamp} ({n}).png"));
            n += 1;
        }
        match std::fs::write(&path, &png) {
            Ok(()) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.notice_short(&format!("캡처를 저장했습니다: {name}"));
            }
            Err(e) => self.notice(&format!("캡처를 저장하지 못했습니다: {e}")),
        }
    }
}

/// `2026-12-12 103015` in local time.
fn chrono_stamp() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("{s}")
    }
}

/// Polls the mouse buttons while the menu is open and reports each new press with the
/// pointer's place in the window (a page window keeps its clicks from the chrome).
#[cfg(windows)]
fn watch_presses(t: &slint::Timer, ui: slint::Weak<crate::MainWindow>) {
    // a test window on another desktop: the real mouse is the user's, not the test's
    if crate::platform::test_desktop().is_some() {
        return;
    }
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let down = || unsafe { [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0) };
    // the right button that opened the menu may still be held
    let was = std::cell::Cell::new(down());
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(25), move || {
        let now = down();
        if now && !was.get() {
            if let Some(ui) = ui.upgrade() {
                if let Some(h) = crate::platform::main_hwnd(ui.window()) {
                    let mut p = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut p);
                        let _ = ScreenToClient(h, &mut p);
                    }
                    let s = ui.window().scale_factor();
                    crate::events::push(Ev::PageMenuPress(p.x as f32 / s, p.y as f32 / s));
                }
            }
        }
        was.set(now);
    });
}
#[cfg(not(windows))]
fn watch_presses(_: &slint::Timer, _: slint::Weak<crate::MainWindow>) {}
