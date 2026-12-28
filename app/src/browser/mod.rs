//! Ties the core tab list to the Slint chrome and the web pages. This file holds the state
//! and sends every event to the module that deals with it:
//! [`tabs`] · [`popups`] · [`page_events`] · [`view`] · [`search`] · [`split`] · [`floats`] ·
//! [`downloads`] · [`session`] · [`settings`] · [`commands`].
use crate::events::{push, push_win, DlEv, Ev, FloatCmd, PageEv, PipMsg, TabDrag, WinId};
use crate::webview::downloads as dl;
use crate::webview::{Engine, Page};
use crate::{chrome, lean, pages, panes, platform, Bridge, DlCmd, MainWindow, Overlay};
use lepton::downloads::{List as DlList, Record, Speed, State as DlState};
use lepton::drag::Target;
use lepton::history::{inline_completion, History};
use lepton::keys::Shortcut;
use lepton::layout::{effective, side_drag, Layout, SideDrag};
use lepton::menus::{Cmd, TabCmd};
use lepton::omnibox::resolve_input;
use crate::float::FloatWin;
use lepton::split::{clamp_inside, fit_float, Board, Divider, Rect, Side, SplitErr, SplitMode};
use lepton::store::{files, load_json, save_json, Session, SessionTab, Settings, SpaceFolder};
use lepton::tabs::{Action, Policy, TabId, Tabs};
use lepton::theme::Theme;
use lepton::{tuning, APP_NAME};
use slint::{ComponentHandle, Timer, TimerMode};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

mod commands;
mod cover;
#[cfg(windows)]
mod slide;
mod downloads;
mod dual;
pub mod engine;
pub mod extensions;
mod find;
mod floats;
mod loading;
mod page_events;
mod page_menu;
mod popups;
mod search;
mod session;
mod settings;
mod split;
mod tabs;
mod view;

#[derive(Default, Clone, Copy)]
struct Meta {
    loading: bool,
    back: bool,
    forward: bool,
}

pub struct Options {
    pub win: WinId,
    pub private: bool,
    /// Only the primary normal window reads/writes `session.json` so extra windows never wipe Space tabs.
    pub primary: bool,
    pub data: PathBuf,
    pub settings: Settings,
    /// Divides the freeze/discard times (test runs only).
    pub policy_scale: u64,
    /// The UI pack's `layout.json`, when it has one (wins over the built-in presets).
    pub pack_layout: Option<Layout>,
    pub theme: Theme,
    /// `--data-dir` as given (a restart into the downloaded engine passes it on).
    pub data_dir: Option<PathBuf>,
}

/// The layout the window shows for these settings.
pub fn window_layout(pack: Option<&Layout>, s: &Settings) -> Layout {
    effective(pack, &s.tab_layout, s.compact, s.sidebar_width)
}

const FULL_NOTICE: &str = "설정 > 화면 나누기에서 '자유'를 켜면 더 나눌 수 있어요";
const NO_VIDEO_NOTICE: &str = "이 페이지에서 영상을 찾지 못했습니다";

/// Screen updates asked for while handling events, done once by [`Browser::flush`].
#[derive(Default, Clone, Copy)]
struct Stale {
    /// The tab list.
    tabs: bool,
    /// Address, title, buttons.
    chrome: bool,
    /// Where pages go.
    layout: bool,
    /// Which processes run in efficiency mode.
    eco: bool,
}

pub struct Browser {
    pub win: WinId,
    /// What the main menu says is off on this website.
    menu_site_off: std::cell::Cell<lepton::menus::SiteOff>,
    pub private: bool,
    pub primary: bool,
    ui: slint::Weak<MainWindow>,
    engine: Rc<RefCell<Engine>>,
    tabs: Tabs,
    folders: Vec<SpaceFolder>,
    open_tab_menu: Vec<TabCmd>,
    pages: HashMap<TabId, Page>,
    meta: HashMap<TabId, Meta>,
    /// Where each page was (address, how far down) when it last left the screen.
    scrolls: HashMap<TabId, (String, f64)>,
    /// Tabs whose page loads again after it was closed: they go back to that place.
    scroll_back: HashSet<TabId>,
    history: Option<History>,
    pub settings: Settings,
    pub data: PathBuf,
    holes: HashMap<String, [f32; 4]>,
    /// Compact mode's panels on their way in and out.
    #[cfg(windows)]
    slides: slide::Slides,
    /// Tabs whose pages are on screen in the main window (the shown group, or the active tab).
    shown: Vec<TabId>,
    /// Split groups and floating windows.
    board: Board,
    /// The dividers on screen (Slint reports drags by index).
    divs: Vec<Divider>,
    /// Dual tab: pages whose links open in the other pane, as last told to them (and whether
    /// links their own scripts follow count too).
    dual_sources: Vec<(TabId, bool)>,
    /// The windows of floating tabs (and picture-in-picture).
    floats: HashMap<TabId, FloatWin>,
    /// Tabs asked to go picture-in-picture, waiting for the page's answer. The page's
    /// `pip:` messages count only then (any site can post them).
    pip_pending: HashMap<TabId, Instant>,
    start: Instant,
    policy_scale: u64,
    save_timer: Timer,
    tick_timer: Timer,
    address_focused: bool,
    /// When the center search bar last opened (a page focus queued just before must not close it).
    cmd_opened: Instant,
    /// Last text typed in the search bar (to tell deleting from typing).
    last_typed: String,
    /// Center search bar mode (address/search, open tabs, or command palette).
    cmd_mode: search::CmdMode,
    pack_layout: Option<Layout>,
    /// Pages created but not loaded yet: kept hidden so the card never flashes white.
    unpainted: HashSet<TabId>,
    /// Keeps the last page on screen until the next one has drawn (`cover.rs`).
    cover: cover::Cover,
    /// A picture over the pages while the engine's GPU process starts over.
    #[cfg(all(windows, feature = "cef"))]
    held: Option<crate::curtain::Curtain>,
    loading: loading::Loading,
    /// Site favicons by host (`chrome::icon_key`), shared by all tabs on that site.
    /// Loaded lazily from `<data>/favicons/<host>.png`; None = this host has no saved icon.
    icons: std::cell::RefCell<HashMap<String, Option<slint::Image>>>,
    /// The download list (newest first), saved in `<data>/downloads.json`.
    dls: DlList,
    /// Saved bookmarks (newest first), saved in `<data>/bookmarks.json`.
    bookmarks: lepton::bookmarks::List,
    speeds: HashMap<u64, Speed>,
    /// Running downloads and the tab whose page started them.
    dl_tab: HashMap<u64, TabId>,
    /// Finished downloads whose file is gone (checked when the panel opens).
    missing: HashSet<u64>,
    /// Pages of closed tabs kept (hidden) until their downloads finish.
    parked: HashMap<TabId, Page>,
    /// Tabs a page opened (new window) and when: if one turns out to be a download, it closes.
    popups: HashMap<TabId, Instant>,
    /// Popup windows (tab → the tab that opened it): the opener stays awake until the popup is
    /// closed (sign-in answers go back to it), and is shown again then.
    openers: HashMap<TabId, TabId>,
    dl_drawn: Instant,
    dl_opened: Instant,
    /// First close with downloads running only warns; a second close within a few seconds quits.
    quit_armed: Option<Instant>,
    /// The window is minimized: no page is shown.
    minimized: bool,
    theme: Theme,
    stale: Cell<Stale>,
    ext: extensions::State,
    /// The session file as last written (not written again unless it changed).
    saved_session: RefCell<Option<Session>>,
    /// A page's right-click menu on screen.
    page_menu: Option<page_menu::OpenMenu>,
    /// The tab the find bar is open on (engines without a bar of their own).
    find_tab: Option<TabId>,
    /// A new search was sent and has not reported a match yet.
    find_fresh: bool,
    /// The match shown last (the engine says 0 after marking the matches again).
    find_at: i32,
    /// The downloadable engine (banner, settings card).
    eng_ui: engine::EngineUi,
    engine_dirty: bool,
    data_dir: Option<PathBuf>,
}

impl Browser {
    pub fn new(ui: &MainWindow, engine: Rc<RefCell<Engine>>, o: Options) -> Browser {
        let history = if o.private {
            None
        } else {
            match History::open(&o.data.join(files::HISTORY)) {
                Ok(h) => Some(h),
                Err(e) => {
                    ui.set_notice(e.into());
                    None
                }
            }
        };
        let dls = if o.private {
            DlList::default()
        } else {
            let (dls, warn): (DlList, _) = load_json(&o.data.join(files::DOWNLOADS));
            if let Some(w) = warn {
                ui.set_notice(w.into());
            }
            let dls = dls.loaded();
            dl::set_next_id(dls.next_id());
            dls
        };
        let bookmarks: lepton::bookmarks::List = if o.private {
            Default::default()
        } else {
            load_json(&o.data.join(files::BOOKMARKS)).0
        };
        dl::set_ask(o.settings.download_ask);
        #[cfg(all(windows, feature = "cef"))]
        crate::gesture::set(&o.settings);
        #[cfg(all(windows, feature = "cef"))]
        crate::webview::dark::set(&o.settings);
        let ext = extensions::State::load(&o.data);
        let win = o.win;
        let b = Browser {
            win,
            menu_site_off: std::cell::Cell::new(chrome::NO_SITE),
            private: o.private,
            primary: o.primary,
            ui: ui.as_weak(),
            engine,
            tabs: Tabs::new(),
            folders: vec![],
            open_tab_menu: vec![],
            pages: HashMap::new(),
            meta: HashMap::new(),
            scrolls: HashMap::new(),
            scroll_back: HashSet::new(),
            history,
            settings: o.settings,
            data: o.data,
            holes: HashMap::new(),
            #[cfg(windows)]
            slides: Default::default(),
            shown: vec![],
            board: Board::default(),
            divs: vec![],
            dual_sources: vec![],
            floats: HashMap::new(),
            pip_pending: HashMap::new(),
            start: Instant::now(),
            policy_scale: o.policy_scale.max(1),
            save_timer: Timer::default(),
            tick_timer: Timer::default(),
            address_focused: false,
            cmd_opened: Instant::now(),
            last_typed: String::new(),
            cmd_mode: search::CmdMode::Address,
            pack_layout: o.pack_layout,
            theme: o.theme,
            unpainted: HashSet::new(),
            cover: Default::default(),
            #[cfg(all(windows, feature = "cef"))]
            held: None,
            loading: Default::default(),
            icons: Default::default(),
            dls,
            bookmarks,
            speeds: HashMap::new(),
            dl_tab: HashMap::new(),
            missing: HashSet::new(),
            parked: HashMap::new(),
            popups: HashMap::new(),
            openers: HashMap::new(),
            dl_drawn: Instant::now(),
            dl_opened: Instant::now(),
            quit_armed: None,
            minimized: false,
            stale: Cell::default(),
            find_tab: None,
            find_fresh: false,
            find_at: 0,
            ext,
            saved_session: RefCell::default(),
            page_menu: None,
            eng_ui: engine::EngineUi::new(engine::Running::now()),
            engine_dirty: true,
            data_dir: o.data_dir.clone(),
        };
        b.refresh_downloads();
        b.ext_bar();
        let every = (tuning::TICK / b.policy_scale.min(tuning::TICK.as_secs()) as u32).max(std::time::Duration::from_secs(1));
        b.tick_timer.start(TimerMode::Repeated, every, move || push_win(win, Ev::Tick));
        b
    }

    pub fn owns_tab(&self, id: TabId) -> bool {
        self.tabs.get(id).is_some()
            || self.pages.contains_key(&id)
            || self.parked.contains_key(&id)
            || self.floats.contains_key(&id)
    }

    pub fn has_ext_popup(&self) -> bool {
        self.ext_popup_page().is_some()
    }

    pub fn has_page_menu(&self) -> bool {
        self.page_menu.is_some()
    }

    pub fn hide_window(&self) {
        if let Some(ui) = self.ui() {
            let _ = ui.hide();
        }
    }

    pub fn recent_history(&self, query: &str, limit: usize) -> Vec<lepton::history::Entry> {
        self.history.as_ref().and_then(|h| h.recent(query, limit).ok()).unwrap_or_default()
    }

    pub fn delete_history(&self, url: &str) {
        if let Some(h) = &self.history {
            let _ = h.delete(url);
        }
    }

    pub fn clear_history(&self) {
        if let Some(h) = &self.history {
            let _ = h.clear();
        }
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_secs()
    }

    fn ui(&self) -> Option<MainWindow> {
        self.ui.upgrade()
    }

    fn notice(&self, text: impl Into<slint::SharedString>) {
        if let Some(ui) = self.ui() {
            ui.set_notice(text.into());
        }
    }

    /// A notice that goes away by itself (a confirmation).
    fn notice_short(&self, text: &str) {
        let Some(ui) = self.ui() else { return };
        let text: slint::SharedString = text.into();
        ui.set_notice(text.clone());
        let w = ui.as_weak();
        Timer::single_shot(tuning::NOTICE_SHORT, move || {
            if let Some(ui) = w.upgrade().filter(|ui| ui.get_notice() == text) {
                ui.set_notice("".into());
            }
        });
    }

    fn mark(&self, set: impl FnOnce(&mut Stale)) {
        let mut s = self.stale.get();
        set(&mut s);
        self.stale.set(s);
    }

    /// Does the screen updates that were asked for.
    pub fn flush(&mut self) {
        let s = self.stale.take();
        if s.layout {
            self.check_find();
            self.layout();
        }
        if s.tabs || s.chrome {
            self.draw_tabs();
        }
        if s.chrome {
            self.draw_chrome();
        }
        if s.eco {
            self.draw_eco();
        }
    }

    pub fn handle(&mut self, ev: Ev) {
        if let Some(l) = ev.log_line() {
            crate::log::line(&l);
        }
        match ev {
            Ev::OpenWindow { .. } | Ev::CloseWindow(_) | Ev::QuitAll => {}
            Ev::Flush => {
                self.flush();
                self.engine_flush();
            }
            Ev::Engine(s) => self.engine_event(s),
            Ev::EngineCmd(c) => self.engine_cmd(c),
            Ev::Back => self.active_page().map_or((), Page::back),
            Ev::Forward => self.active_page().map_or((), Page::forward),
            Ev::Reload => self.active_page().map_or((), Page::reload),
            Ev::Stop => self.active_page().map_or((), Page::stop),
            Ev::NewTab => self.new_tab(),
            Ev::CloseTab(id) => self.remove_tab(id),
            Ev::CloseGroup(id) => self.close_group(id),
            Ev::ClearTemporary => self.clear_temporary(),
            Ev::ActivateTab(id) => self.activate(id),
            Ev::ToggleMute(id) => self.toggle_mute(id),
            Ev::AddFolder => self.add_folder(),
            Ev::ToggleFolder(id) => self.toggle_folder(id),
            Ev::RenameFolder(id, name) => self.rename_folder(id, &name),
            Ev::RemoveFolder(id) => self.remove_folder(id),
            Ev::TabMenuOpening(state) => {
                let folders: Vec<(u64, String)> = self.folders.iter().map(|f| (f.id, f.name.clone())).collect();
                let entries = lepton::menus::tab_menu_with_folders(state, &folders, chrome::MAC);
                if let Some(ui) = self.ui() {
                    ui.global::<Bridge>().set_tab_menu_rows(chrome::menu_model(&entries));
                }
                self.open_tab_menu = entries.iter().map(|e| e.cmd).collect();
            }
            Ev::TabMenuPick(id, row) => {
                if let Some(&cmd) = self.open_tab_menu.get(row) {
                    self.tab_menu(id, cmd);
                }
            }
            Ev::TabMenu(id, cmd) => self.tab_menu(id, cmd),
            Ev::PageMenuPick(row) => self.page_menu_pick(row),
            Ev::PageMenuKey(k) => self.page_menu_key(&k),
            Ev::PageMenuClosed => self.close_page_menu(false),
            Ev::PageMenuPress(x, y) => self.page_menu_press(x, y),
            Ev::FindText(text) => self.find_text(&text),
            Ev::FindStep(forward) => self.find_step(forward),
            Ev::FindClosed => self.find_closed(),
            Ev::TabDrag(d) => self.drag_over(d),
            Ev::TabDrop(d) => self.drop_tab(d),
            Ev::TabDragCancel => crate::dropguide::hide(),
            Ev::Divider(i, pos, done) => self.drag_divider(i, pos, done),
            Ev::Dual(cmd) => self.dual_cmd(cmd),
            Ev::FloatCmd(id, cmd) => self.float_cmd(id, cmd),
            Ev::MainMoved => self.place_floats(),
            Ev::EditAddress => self.focus_address(),
            Ev::Command(text, new) => self.command(&text, new),
            Ev::Typing(text) => self.suggest(&text),
            Ev::AddressFocus(on) => self.address_focus(on),
            Ev::ChromeBlur => self.chrome_blur(),
            Ev::LeftFront => self.left_front(),
            Ev::PagePress(x, y) => self.page_press(x, y),
            Ev::Menu(cmd) => self.menu(cmd),
            Ev::MenuPick(row) => {
                let m = lepton::menus::main_menu(self.settings.compact, self.settings.tabs_top(), self.menu_site_off.get(), chrome::MAC);
                if let Some(e) = m.get(row) {
                    self.menu(e.cmd);
                }
            }
            Ev::OpenNotices => self.open_notices(),
            Ev::Hole(name, rect) => {
                let rect = rect.filter(|_| self.hole_mounted(&name));
                let popup_gone = rect.is_none() && name == extensions::POPUP_HOLE;
                // compact auto-hide coming and going, for the smoke test (not while it slides)
                if (name.starts_with("auto-") || name == "title" || name == "dual") && self.holes.contains_key(&name) != rect.is_some() {
                    crate::log::line(&format!("autohide: {name} at {:.1}s {}", self.start.elapsed().as_secs_f32(), if rect.is_some() { "shown" } else { "hidden" }));
                }
                #[cfg(windows)]
                if slide::slides(&name) {
                    return self.slide(name, rect);
                }
                match rect {
                    Some(r) => self.holes.insert(name, r),
                    None => self.holes.remove(&name),
                };
                self.mark(|s| s.layout = true);
                if popup_gone {
                    self.ext_popup_closed();
                }
            }
            Ev::CoverPicture(seq, drop) => self.cover_picture_step(seq, drop),
            #[cfg(windows)]
            Ev::SlideStep => self.slide_step(),
            #[cfg(not(windows))]
            Ev::SlideStep => {}
            Ev::ContentChanged => self.mark(|s| s.layout = true),
            Ev::SideResized(w, floating) => self.side_resized(w, floating),
            Ev::DismissNotice => self.notice(""),
            Ev::Key(extensions::POPUP, Shortcut::CloseTab) => self.ext_close_popup(),
            Ev::Key(id, k) => self.key(id, k),
            Ev::ChromeKey(k) => {
                let a = self.tabs.active().unwrap_or(TabId::MAX);
                self.key(a, k)
            }
            Ev::Page(extensions::POPUP, pe) => self.ext_popup_event(pe),
            Ev::Ext(e) => self.ext_event(e),
            Ev::ExtPick(row) => self.ext_pick(row),
            Ev::Page(id, pe) => self.page_event(id, pe),
            Ev::Dl(e) => self.download_event(e),
            Ev::DlCmd(cmd, id) => self.download_cmd(cmd, id),
            Ev::SaveSession => self.save_session(),
            Ev::Minimized(on) => self.set_minimized(on),
            Ev::Remote(urls, _) => self.open_links(&urls),
            Ev::Tick => self.tick(),
            Ev::Memory | Ev::GpuRestart(_) | Ev::GpuRestarted => {}
        }
    }
}


/// The address bar shows nothing for a new tab.
fn address_text(url: &str) -> String {
    if pages::is_newtab(url) {
        String::new()
    } else {
        url.to_string()
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
