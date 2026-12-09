//! Ties the core tab list to the Slint chrome and the web pages.
use crate::events::{push, DlEv, Ev, PageEv, Shortcut};
use crate::webview::downloads as dl;
use crate::webview::{Engine, Page};
use crate::{chrome, lean, pages, panes, platform, Bridge, MainWindow, Overlay};
use axnox_browser::downloads::{List as DlList, Record, Speed, State as DlState};
use axnox_browser::history::History;
use axnox_browser::layout::{effective, side_drag, Layout, SideDrag};
use axnox_browser::omnibox::resolve_input;
use crate::float::FloatWin;
use axnox_browser::split::{clamp_inside, fit_float, Board, Divider, Rect, Side, SplitErr, SplitMode};
use axnox_browser::store::{load_json, save_json, Session, SessionTab, Settings};
use axnox_browser::tabs::{Action, TabId, Tabs};
use slint::{ComponentHandle, Timer, TimerMode};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy)]
struct Meta {
    loading: bool,
    back: bool,
    forward: bool,
}

pub struct Options {
    pub data: PathBuf,
    pub settings: Settings,
    /// Divides the freeze/discard times (test runs only).
    pub policy_scale: u64,
    /// The UI pack's `layout.json`, when it has one (wins over the built-in presets).
    pub pack_layout: Option<Layout>,
}

/// The layout the window shows for these settings.
pub fn window_layout(pack: Option<&Layout>, s: &Settings) -> Layout {
    effective(pack, &s.tab_layout, s.compact, s.sidebar_width)
}

/// How long a new page may stay hidden while it loads (no white flash), at most.
const REVEAL_AFTER: Duration = Duration::from_millis(1500);

pub struct Browser {
    ui: slint::Weak<MainWindow>,
    engine: Engine,
    tabs: Tabs,
    pages: HashMap<TabId, Page>,
    meta: HashMap<TabId, Meta>,
    history: Option<History>,
    pub settings: Settings,
    pub data: PathBuf,
    holes: HashMap<String, [f32; 4]>,
    /// Tabs whose pages are on screen in the main window (the shown group, or the active tab).
    shown: Vec<TabId>,
    /// Split groups and floating windows.
    board: Board,
    /// The dividers on screen (Slint reports drags by index).
    divs: Vec<Divider>,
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
    pack_layout: Option<Layout>,
    /// Pages created but not loaded yet: kept hidden so the card never flashes white.
    unpainted: HashSet<TabId>,
    /// Site favicons by host (`chrome::icon_key`), shared by all tabs on that site.
    /// Loaded lazily from `<data>/favicons/<host>.png`; None = this host has no saved icon.
    icons: std::cell::RefCell<HashMap<String, Option<slint::Image>>>,
    /// The download list (newest first), saved in `<data>/downloads.json`.
    dls: DlList,
    speeds: HashMap<u64, Speed>,
    /// Running downloads and the tab whose page started them.
    dl_tab: HashMap<u64, TabId>,
    /// Finished downloads whose file is gone (checked when the panel opens).
    missing: HashSet<u64>,
    /// Pages of closed tabs kept (hidden) until their downloads finish.
    parked: HashMap<TabId, Page>,
    /// Tabs a page opened (new window) and when: if one turns out to be a download, it closes.
    popups: HashMap<TabId, Instant>,
    dl_drawn: Instant,
    dl_opened: Instant,
    /// First close with downloads running only warns; a second close within a few seconds quits.
    quit_armed: Option<Instant>,
    /// The window is minimized: no page is shown.
    minimized: bool,
}

impl Browser {
    pub fn new(ui: &MainWindow, engine: Engine, o: Options) -> Browser {
        let history = match History::open(&o.data.join("history.sqlite")) {
            Ok(h) => Some(h),
            Err(e) => {
                ui.set_notice(e.into());
                None
            }
        };
        let (dls, warn): (DlList, _) = load_json(&o.data.join("downloads.json"));
        if let Some(w) = warn {
            ui.set_notice(w.into());
        }
        let dls = dls.loaded();
        dl::set_next_id(dls.next_id());
        dl::set_ask(o.settings.download_ask);
        let b = Browser {
            ui: ui.as_weak(),
            engine,
            tabs: Tabs::new(),
            pages: HashMap::new(),
            meta: HashMap::new(),
            history,
            settings: o.settings,
            data: o.data,
            holes: HashMap::new(),
            shown: vec![],
            board: Board::default(),
            divs: vec![],
            floats: HashMap::new(),
            pip_pending: HashMap::new(),
            start: Instant::now(),
            policy_scale: o.policy_scale.max(1),
            save_timer: Timer::default(),
            tick_timer: Timer::default(),
            address_focused: false,
            cmd_opened: Instant::now(),
            last_typed: String::new(),
            pack_layout: o.pack_layout,
            unpainted: HashSet::new(),
            icons: Default::default(),
            dls,
            speeds: HashMap::new(),
            dl_tab: HashMap::new(),
            missing: HashSet::new(),
            parked: HashMap::new(),
            popups: HashMap::new(),
            dl_drawn: Instant::now(),
            dl_opened: Instant::now(),
            quit_armed: None,
            minimized: false,
        };
        b.refresh_downloads();
        let every = Duration::from_secs((30 / b.policy_scale).max(1));
        b.tick_timer.start(TimerMode::Repeated, every, || push(Ev::Tick));
        b
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_secs()
    }

    fn ui(&self) -> Option<MainWindow> {
        self.ui.upgrade()
    }

    // ---- session ---------------------------------------------------------------------

    /// Saved Space tabs always come back (asleep); one-time tabs only with `temporary`.
    /// `show`: open something (the last tab if it came back, else a new tab); false when the
    /// command line opens pages itself.
    pub fn restore(&mut self, s: &Session, temporary: bool, show: bool) {
        let now = self.now();
        let ids: Vec<Option<TabId>> = s
            .tabs
            .iter()
            .map(|t| (t.pinned || temporary).then(|| self.tabs.open_discarded(&t.url, &t.title, t.pinned, now)))
            .collect();
        // split groups come back as they were (pages load when shown); floating windows
        // open again once the main window shows a tab
        self.board = Board::from_session(&s.groups, &s.floats, &|i| ids.get(i).copied().flatten());
        let floats: Vec<(TabId, Rect)> = self.board.floats().iter().map(|f| (f.tab, f.rect)).collect();
        for (id, _) in &floats {
            self.board.unfloat(*id);
        }
        if !show {
            self.refresh_tabs();
        } else {
            match ids.get(s.active).copied().flatten().filter(|id| !floats.iter().any(|f| f.0 == *id)) {
                Some(id) => self.activate(id),
                None => self.blank_tab(),
            }
        }
        for (id, r) in floats {
            self.float_tab(id, Some(r), false);
        }
    }

    pub fn session(&self) -> Session {
        let list = self.tabs.list();
        let (groups, floats) = self.board.to_session(&|id| list.iter().position(|t| t.id == id));
        Session {
            tabs: list.iter().map(|t| SessionTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned }).collect(),
            active: self.tabs.active().and_then(|a| list.iter().position(|t| t.id == a)).unwrap_or(0),
            groups,
            floats,
            ..Session::default()
        }
    }

    pub fn save_session(&self) {
        if let Err(e) = save_json(&self.data.join("session.json"), &self.session()) {
            if let Some(ui) = self.ui() {
                ui.set_notice(e.into());
            }
        }
    }

    fn changed(&self) {
        self.save_timer.start(TimerMode::SingleShot, Duration::from_secs(2), || push(Ev::SaveSession));
    }

    // ---- tabs ------------------------------------------------------------------------

    fn create_page(&mut self, id: TabId, url: &str) {
        let Some(ui) = self.ui() else { return };
        let first = self.engine.is_new();
        let Some(hwnd) = platform::main_hwnd(ui.window()) else {
            crate::log::line("create_page: no window handle");
            return;
        };
        crate::log::line(&format!("create_page {id} {url} parent {:?}", hwnd.0));
        match Page::create(&mut self.engine, &platform::Parent(hwnd), id, url) {
            Ok(p) => {
                if first {
                    crate::adblock::sync(&p.webview(), crate::adblock::bundled_dir().as_deref(), self.settings.adblock);
                    dl::set_folder(&p.webview(), self.settings.download_dir.as_deref());
                    crate::webview::profile::set_tracking(&p.webview(), &self.settings.tracking);
                }
                // every new view sets the profile's color scheme to dark: put the choice back
                crate::webview::profile::set_color_scheme(&p.webview(), &self.settings.page_theme);
                if self.settings.zoom != 100 {
                    p.set_zoom(self.settings.zoom);
                }
                self.pages.insert(id, p);
                self.unpainted.insert(id);
                Timer::single_shot(REVEAL_AFTER, move || push(Ev::Page(id, PageEv::Reveal)));
                if self.floats.get(&id).is_some_and(|w| w.hwnd().is_some()) {
                    self.attach_page(id);
                }
            }
            Err(e) => {
                crate::log::line(&e);
                ui.set_notice(e.into())
            }
        }
    }

    pub fn open_tab(&mut self, url: &str, after_active: bool, activate: bool) -> TabId {
        let id = self.tabs.open(url, after_active, self.now());
        self.create_page(id, url);
        if activate {
            self.activate(id);
        } else {
            self.refresh_tabs();
        }
        self.changed();
        id
    }

    /// "New tab" from the user (Ctrl+T, +): only the center search bar; the tab is made when
    /// it is accepted. With nothing on screen a blank tab comes first.
    pub fn new_tab(&mut self) {
        if self.tabs.active().is_none() {
            self.blank_tab();
        } else {
            self.open_command(true);
        }
    }

    /// A new-tab page with the search bar over it (nothing else to show).
    pub fn blank_tab(&mut self) {
        self.open_tab(pages::NEWTAB, false, true);
        self.open_command(true);
    }

    fn active_is_blank(&self) -> bool {
        self.tabs.active().and_then(|a| self.tabs.get(a)).is_some_and(|t| pages::is_newtab(&t.url))
    }

    /// Shows the center search bar. `new`: accepting opens a new tab (unless the active tab
    /// is a blank new-tab page, which is used instead); else it navigates the active tab.
    fn open_command(&mut self, new: bool) {
        let text = if new || self.active_is_blank() {
            String::new()
        } else {
            self.tabs.active().and_then(|a| self.tabs.get(a)).map(|t| address_text(&t.url)).unwrap_or_default()
        };
        // keyboard focus is in the page's window: typing must reach the bar
        if let Some(p) = self.active_page() {
            p.focus_parent();
        }
        self.address_focused = true;
        self.cmd_opened = Instant::now();
        self.last_typed.clear();
        let Some(ui) = self.ui() else { return };
        ui.global::<Bridge>().set_suggestions(chrome::suggest_model(&[], &|_| None));
        let ov = ui.global::<Overlay>();
        ov.set_sugg_index(-1);
        ov.set_cmd_new(new);
        ov.set_cmd_text(text.into());
        if ov.get_cmd_open() {
            // already open: take focus again (new text is shown on the next open)
            ov.set_cmd_open(false);
        }
        ov.set_cmd_open(true);
        ov.set_menu_open(false);
        ov.set_dl_open(false);
    }

    fn close_command(&mut self) {
        let Some(ui) = self.ui() else { return };
        let ov = ui.global::<Overlay>();
        if ov.get_cmd_open() {
            ov.set_cmd_open(false);
            self.address_focused = false;
            self.refresh_chrome();
        }
    }

    fn command(&mut self, text: &str, new: bool) {
        self.close_command();
        self.address_focused = false;
        let url = resolve_input(text, &self.settings.search);
        if url.is_empty() {
            return;
        }
        if new && !self.active_is_blank() {
            self.open_tab(&url, false, true);
            if let Some(p) = self.active_page() {
                p.focus();
            }
        } else {
            self.submit(text);
        }
    }

    pub fn activate(&mut self, id: TabId) {
        if self.board.float_of(id).is_some() {
            // a floating tab never becomes the main window's tab: its window comes forward
            if let Some(w) = self.floats.get(&id) {
                w.front();
            }
            let cur = self.tabs.active().filter(|&a| a != id && self.board.float_of(a).is_none());
            if cur.is_none() {
                match self.next_main(id) {
                    Some(n) => self.activate(n),
                    None => self.blank_tab(),
                }
            }
            return;
        }
        let now = self.now();
        for a in self.tabs.activate(id, now) {
            self.act(a);
        }
        self.board.set_focus(id);
        self.show_active();
        self.changed();
    }

    fn act(&mut self, a: Action) {
        crate::log::line(&format!("act {a:?}"));
        match a {
            Action::Restore(id) => {
                let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
                self.meta.remove(&id);
                self.create_page(id, &url);
            }
            Action::Thaw(id) => {
                if let Some(p) = self.pages.get(&id) {
                    lean::thaw(p);
                }
            }
            Action::Freeze(id) => {
                if let Some(p) = self.pages.get(&id) {
                    lean::freeze(p);
                }
            }
            Action::Discard(id) => {
                self.drop_page(id);
                self.unpainted.remove(&id);
                self.meta.remove(&id);
            }
        }
    }

    /// Closes a tab's page, or hides it until its downloads are done.
    fn drop_page(&mut self, id: TabId) {
        if let Some(p) = self.pages.remove(&id) {
            if self.dl_tab.values().any(|&t| t == id) {
                p.show(false);
                self.parked.insert(id, p);
            }
        }
    }

    /// X, Ctrl+W, middle click: a saved Space tab only goes to sleep, a one-time tab closes.
    pub fn close_tab(&mut self, id: TabId) {
        if self.tabs.get(id).is_some_and(|t| t.pinned) {
            self.sleep_tab(id);
        } else {
            self.remove_tab(id);
        }
    }

    /// Puts a Space tab to sleep (page closed, tab kept). The view moves to the top
    /// one-time tab, or a new tab.
    fn sleep_tab(&mut self, id: TabId) {
        let now = self.now();
        let was_active = self.tabs.active() == Some(id);
        if let Some(a) = self.tabs.unload(id, now) {
            self.act(a);
        }
        let pane = self.leave_group(id);
        if was_active {
            match pane.or_else(|| self.tabs.fallback(id)) {
                Some(next) => self.activate(next),
                None => self.blank_tab(),
            }
        } else {
            self.refresh_tabs();
        }
        self.changed();
    }

    /// "↓ 탭 정리": closes every one-time tab below the divider.
    fn clear_temporary(&mut self) {
        for id in self.tabs.clear_temporary() {
            self.popups.remove(&id);
            self.drop_page(id);
            self.unpainted.remove(&id);
            self.meta.remove(&id);
            self.leave_group(id);
        }
        if self.tabs.active().is_none() {
            self.blank_tab();
        } else {
            self.refresh_tabs();
        }
        self.changed();
    }

    pub fn remove_tab(&mut self, id: TabId) {
        self.popups.remove(&id);
        self.drop_page(id);
        self.unpainted.remove(&id);
        self.meta.remove(&id);
        let pane = self.leave_group(id).filter(|_| self.tabs.active() == Some(id));
        match self.tabs.close(id, self.now()).map(|next| pane.unwrap_or(next)) {
            Some(next) => self.activate(next),
            None => self.blank_tab(),
        }
        self.changed();
    }

    fn reopen(&mut self) {
        if let Some(id) = self.tabs.reopen_closed(self.now()) {
            self.activate(id);
        }
    }

    fn cycle(&mut self, step: isize) {
        let list = self.tabs.list();
        if list.is_empty() {
            return;
        }
        let i = self.tabs.active().and_then(|a| list.iter().position(|t| t.id == a)).unwrap_or(0) as isize;
        let n = list.len() as isize;
        // floating tabs are not in the main window's rotation
        let Some(id) = (1..=n)
            .map(|k| list[((i + step * k) % n + n) as usize % n as usize].id)
            .find(|&t| self.board.float_of(t).is_none())
        else {
            return;
        };
        self.activate(id);
    }

    fn active_page(&self) -> Option<&Page> {
        self.tabs.active().and_then(|a| self.pages.get(&a))
    }

    /// Shows the active tab (with its split group), hides what left the screen, and
    /// updates the chrome.
    fn show_active(&mut self) {
        let want: Vec<TabId> = match self.tabs.active() {
            Some(a) => panes::place(&self.board, a, Rect::default()).into_iter().map(|(t, _)| t).collect(),
            None => vec![],
        };
        if want != self.shown {
            let gone: Vec<TabId> = self.shown.iter().copied().filter(|t| !want.contains(t)).collect();
            for t in gone {
                if let Some(p) = self.pages.get(&t) {
                    p.show(false);
                }
                self.trim(t);
            }
            self.shown = want;
            let now = self.now();
            let visible = self.board.visible(self.tabs.active());
            for a in self.tabs.set_shown(&visible, now) {
                self.act(a);
            }
            self.layout();
            for t in self.shown.clone() {
                self.reveal(t);
            }
        } else {
            self.refresh_panes();
            if let Some(a) = self.tabs.active() {
                self.reveal(a);
            }
        }
        self.refresh_chrome();
        self.refresh_eco();
    }

    /// Takes a tab out of its split group (closed, asleep). Returns the pane that takes over
    /// the group's focus, if the group is still on screen.
    /// `shown` keeps the tab until [`Self::show_active`] sees the change and lays out again.
    fn leave_group(&mut self, id: TabId) -> Option<TabId> {
        if self.board.float_of(id).is_some() {
            self.close_float(id);
            return None;
        }
        let focus = self.board.group_of(id).map(|g| g.focus);
        let g = self.board.remove(id);
        let next = match g {
            Some(g) => self.board.groups().iter().find(|x| x.id == g).map(|x| x.focus),
            None => {
                // the group dissolved: the other pane is the one left on screen
                self.shown.iter().copied().find(|&t| t != id)
            }
        };
        focus.and(next)
    }

    /// Shows the page of `id` if it is the visible tab and has painted something.
    fn reveal(&self, id: TabId) {
        if !self.shown.contains(&id) || self.unpainted.contains(&id) || self.minimized {
            return;
        }
        if let Some(p) = self.pages.get(&id) {
            lean::untrim(p);
            p.show(true);
            if !self.address_focused && self.tabs.active() == Some(id) {
                p.focus();
            }
        }
    }

    /// Low memory mode for a page out of sight, unless it is playing sound.
    fn trim(&self, id: TabId) {
        if self.tabs.get(id).is_some_and(|t| t.audible) {
            return;
        }
        if let Some(p) = self.pages.get(&id) {
            lean::trim(p);
        }
    }

    /// Minimized: the visible page stops drawing too (sound keeps playing).
    fn set_minimized(&mut self, on: bool) {
        if self.minimized == on {
            return;
        }
        self.minimized = on;
        for id in self.shown.clone() {
            if on {
                if let Some(p) = self.pages.get(&id) {
                    p.show(false);
                }
                self.trim(id);
            } else {
                self.reveal(id);
            }
        }
        self.refresh_eco();
    }

    /// Puts the layout for the current settings (and pack) on the window.
    fn apply_layout(&self) {
        let Some(ui) = self.ui() else { return };
        let l = window_layout(self.pack_layout.as_ref(), &self.settings);
        chrome::apply_layout(&ui, &l, self.settings.compact, self.settings.tab_layout == "top");
    }

    fn toggle_compact(&mut self) {
        let mut s = self.settings.clone();
        s.compact = !s.compact;
        self.apply_settings(s);
    }

    fn toggle_tab_side(&mut self) {
        if self.pack_layout.is_some() {
            if let Some(ui) = self.ui() {
                ui.set_notice("UI 팩의 layout.json을 쓰는 중이라 탭 위치는 팩이 정합니다".into());
            }
            return;
        }
        let mut s = self.settings.clone();
        s.tab_layout = if s.tab_layout == "top" { "sidebar".into() } else { "top".into() };
        self.apply_settings(s);
    }

    /// Efficiency mode for every renderer that isn't drawing the visible tab.
    fn refresh_eco(&self) {
        if let Some(env) = self.engine.env() {
            // minimized: only a tab playing sound keeps full speed
            let visible: Vec<_> = self
                .board
                .visible(self.tabs.active())
                .into_iter()
                .filter(|&t| !self.minimized || self.tabs.get(t).is_some_and(|x| x.audible) || self.board.float_of(t).is_some_and(|f| f.pip))
                .filter_map(|t| self.pages.get(&t).map(Page::webview))
                .collect();
            crate::eco::refresh(env, &visible);
        }
    }

    /// A site's icon (tabs, search suggestions): memory cache, then `<data>/favicons/<host>.png`.
    fn icon_for(&self, url: &str) -> Option<slint::Image> {
        // the browser's own pages (new tab, settings) wear the app icon
        if url.starts_with("axnox://") {
            return chrome::app_icon();
        }
        let key = chrome::icon_key(url);
        if !chrome::icon_file_ok(&key) {
            return None;
        }
        let dir = self.data.join("favicons");
        self.icons
            .borrow_mut()
            .entry(key)
            .or_insert_with_key(|k| std::fs::read(dir.join(format!("{k}.png"))).ok().and_then(|b| chrome::decode_icon(&b)))
            .clone()
    }

    fn refresh_tabs(&self) {
        let Some(ui) = self.ui() else { return };
        let meta = &self.meta;
        let board = &self.board;
        let order: Vec<TabId> = self.tabs.list().iter().map(|t| t.id).collect();
        let side = !ui.global::<Bridge>().get_tabs_top();
        let groups = self.display_rows(&order, side);
        let pinned_rows = groups.iter().filter(|r| self.tabs.get(r[0]).is_some_and(|t| t.pinned)).count();
        let rows = chrome::tab_rows(
            self.tabs.list(),
            &groups,
            &|row| board.group_of(row[0]).filter(|_| row.len() > 1).map_or(row[0], |g| g.focus),
            &|id| meta.get(&id).is_some_and(|m| m.loading),
            &|url| self.icon_for(url),
            &|id| board.group_of(id).is_some(),
            &|id| board.float_of(id).is_some(),
        );
        let br = ui.global::<Bridge>();
        if let Some(fresh) = chrome::set_tab_rows(br.get_tabs(), rows) {
            br.set_tabs(fresh);
        }
        br.set_pinned_count(pinned_rows as i32);
        let active = self.tabs.active().map_or(-1, |a| a as i32);
        br.set_active_id(active);
        br.set_active_row(groups.iter().position(|r| r.iter().any(|&id| id as i32 == active)).map_or(-1, |i| i as i32));
    }

    /// Rows of the tab list: in the side list a split group is one row; the top strip shows
    /// every tab.
    fn display_rows(&self, order: &[TabId], side: bool) -> Vec<Vec<TabId>> {
        if side {
            axnox_browser::split::rows(order, &|t| self.board.group_of(t).map(|g| g.id))
        } else {
            order.iter().map(|&t| vec![t]).collect()
        }
    }

    /// Moves a side-list row (a tab, or a whole split group) to row `row` of a section.
    fn place_row(&mut self, id: TabId, row: usize, pinned: bool) {
        let ids = match self.board.group_of(id) {
            Some(g) => {
                let set = self.board.members(g.id);
                self.tabs.list().iter().map(|t| t.id).filter(|t| set.contains(t)).collect()
            }
            None => vec![id],
        };
        let board = &self.board;
        self.tabs.place_block(&ids, row, pinned, &|t| board.group_of(t).map(|g| g.id));
        self.refresh_tabs();
        self.changed();
    }

    fn refresh_chrome(&self) {
        self.refresh_tabs();
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        let tab = self.tabs.active().and_then(|a| self.tabs.get(a));
        let m = self.tabs.active().and_then(|a| self.meta.get(&a)).copied().unwrap_or_default();
        br.set_loading(m.loading);
        br.set_can_back(m.back);
        br.set_can_forward(m.forward);
        if !self.address_focused {
            br.set_address(tab.map(|t| address_text(&t.url)).unwrap_or_default().into());
        }
        let title = tab.map(|t| t.title.as_str()).filter(|t| !t.is_empty());
        ui.set_win_title(
            match title {
                Some(t) => format!("{t} — AxNox Browser"),
                None => "AxNox Browser".into(),
            }
            .into(),
        );
    }

    /// Ctrl+L, F6, Alt+D, a click on the address: the center bar with this page's address.
    fn focus_address(&mut self) {
        self.open_command(false);
    }

    // ---- layout ----------------------------------------------------------------------

    /// The page area in physical pixels.
    fn content_px(&self) -> Option<(i32, i32, i32, i32, f32)> {
        let ui = self.ui()?;
        let s = ui.window().scale_factor();
        let x = (ui.get_cx() * s).round() as i32;
        let y = (ui.get_cy() * s).round() as i32;
        let r = ((ui.get_cx() + ui.get_cw()) * s).round() as i32;
        let b = ((ui.get_cy() + ui.get_ch()) * s).round() as i32;
        Some((x, y, r - x, b - y, s))
    }

    /// The page area in logical px, at (0, 0).
    fn area(&self) -> Rect {
        self.ui().map_or(Rect::default(), |ui| Rect { x: 0., y: 0., w: ui.get_cw(), h: ui.get_ch() })
    }

    fn mode(&self) -> SplitMode {
        SplitMode::from_key(&self.settings.split_mode)
    }

    fn layout(&mut self) {
        let Some((x, y, _, _, s)) = self.content_px() else { return };
        let Some(ui) = self.ui() else { return };
        let (cx, cy) = (ui.get_cx(), ui.get_cy());
        let holes: Vec<[f32; 4]> = self.holes.values().map(|[hx, hy, hw, hh]| [hx - cx, hy - cy, *hw, *hh]).collect();
        let radius = (ui.get_card_radius() * s).round() as i32;
        let Some(active) = self.tabs.active() else { return };
        for (id, r) in panes::place(&self.board, active, self.area()) {
            let Some(p) = self.pages.get_mut(&id) else { continue };
            // round edges, not sizes, so neighbouring panes keep the same gap
            let l = x + (r.x * s).round() as i32;
            let t = y + (r.y * s).round() as i32;
            let w = x + ((r.x + r.w) * s).round() as i32 - l;
            let h = y + ((r.y + r.h) * s).round() as i32 - t;
            p.set_bounds(l, t, w, h, radius);
            let px = |v: f32| (v * s).round() as i32;
            p.set_holes(panes::holes_for(r, &holes).into_iter().map(|[a, b, c, d]| [px(a), px(b), px(c), px(d)]).collect());
        }
        let br = ui.global::<Bridge>();
        br.set_page_x(cx);
        br.set_page_y(cy);
        br.set_page_w(ui.get_cw());
        br.set_page_h(ui.get_ch());
        self.refresh_panes();
        self.place_floats();
    }

    /// The pane under (x, y) page-area px and where a tab dropped there would go.
    fn drop_target(&self, x: f32, y: f32) -> Option<(TabId, Rect, Option<Side>)> {
        let a = self.tabs.active()?;
        let (t, r) = panes::place(&self.board, a, self.area()).into_iter().find(|(_, r)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)?;
        Some((t, r, axnox_browser::split::drop_zone(r, x, y)))
    }

    /// While a tab is dragged over the page: the guide shows where it would go.
    fn drag_over(&mut self, id: TabId, x: f32, y: f32) {
        let target = if x < 0.0 { None } else { self.drop_target(x, y).filter(|(t, _, _)| *t != id) };
        let (Some((_, r, zone)), Some(ui), Some((px, py, _, _, s))) = (target, self.ui(), self.content_px()) else {
            crate::dropguide::hide();
            return;
        };
        let Some(hwnd) = platform::main_hwnd(ui.window()) else { return };
        let g = axnox_browser::split::zone_rect(r, zone);
        let p = |v: f32| (v * s).round() as i32;
        crate::dropguide::show(hwnd, px + p(g.x), py + p(g.y), p(g.w), p(g.h));
    }

    /// A tab dropped on the page: an edge splits that pane, the middle shows it there.
    fn drop_on_page(&mut self, id: TabId, x: f32, y: f32) {
        crate::dropguide::hide();
        let Some((target, _, zone)) = self.drop_target(x, y) else { return };
        if target == id {
            return;
        }
        if self.mode() != SplitMode::Float && self.board.float_of(id).is_some() {
            self.close_float(id);
        }
        if self.mode() == SplitMode::Float {
            // free mode: the tab floats where it was dropped
            let d = crate::float::default_rect(self.area());
            let r = Rect { x: x - d.w / 2.0, y: y - 14.0, ..d };
            let r = clamp_inside(r, self.area());
            self.float_tab(id, Some(r), false);
            return;
        }
        match zone {
            Some(side) => {
                let mode = match self.mode() {
                    SplitMode::Float => SplitMode::Tile,
                    m => m,
                };
                match self.board.split(target, id, side, mode) {
                    Ok(_) => self.activate(id),
                    Err(SplitErr::Full) => {
                        if let Some(ui) = self.ui() {
                            ui.set_notice("설정 > 화면 나누기에서 '자유'를 켜면 더 나눌 수 있어요".into());
                        }
                    }
                    Err(_) => {}
                }
            }
            None => {
                // the middle: this tab takes that pane's place (or simply shows)
                self.board.replace(target, id);
                self.activate(id);
            }
        }
        self.changed();
    }

    /// The pane outlines and dividers the chrome draws in the gaps between pages.
    fn refresh_panes(&mut self) {
        let Some(ui) = self.ui() else { return };
        let area = self.area();
        let (boxes, divs) = match self.tabs.active() {
            Some(a) if self.board.group_of(a).is_some() => (
                panes::place(&self.board, a, area)
                    .into_iter()
                    .map(|(t, r)| crate::PaneBox { x: r.x, y: r.y, w: r.w, h: r.h, focused: t == a })
                    .collect(),
                panes::lines(&self.board, a, area),
            ),
            _ => (vec![], vec![]),
        };
        let rows: Vec<crate::DividerBox> = divs
            .iter()
            .map(|d| crate::DividerBox { x: d.rect.x, y: d.rect.y, w: d.rect.w, h: d.rect.h, row: d.dir == axnox_browser::split::Dir::Row })
            .collect();
        self.divs = divs;
        let br = ui.global::<Bridge>();
        if let Some(m) = chrome::set_rows(br.get_panes(), boxes) {
            br.set_panes(m);
        }
        if let Some(m) = chrome::set_rows(br.get_dividers(), rows) {
            br.set_dividers(m);
        }
    }

    /// A divider was dragged: `pos` is where it starts now (page-area coordinates).
    fn drag_divider(&mut self, i: usize, pos: f32, done: bool) {
        let (Some(d), Some(a)) = (self.divs.get(i).cloned(), self.tabs.active()) else { return };
        let Some(g) = self.board.group_of(a).map(|g| g.id) else { return };
        let area = self.area();
        self.board.set_ratio(g, &d.path, pos, area, axnox_browser::split::GAP);
        self.layout();
        if done {
            self.changed();
        }
    }

    /// Shows `other` next to the active tab.
    fn split_with(&mut self, other: TabId, side: Side) {
        let Some(a) = self.tabs.active() else { return };
        if other == a {
            return self.split_new(side);
        }
        let mode = self.mode();
        if mode == SplitMode::Float {
            return self.float_tab(other, None, false);
        }
        if self.board.float_of(other).is_some() {
            // a floating tab comes back into the main window to be a pane
            self.close_float(other);
        }
        match self.board.split(a, other, side, mode) {
            Ok(_) => {
                self.activate(other);
            }
            Err(SplitErr::Full) => {
                if let Some(ui) = self.ui() {
                    ui.set_notice("설정 > 화면 나누기에서 '자유'를 켜면 더 나눌 수 있어요".into());
                }
            }
            Err(_) => {}
        }
    }

    /// A new pane with a new-tab page and the search bar (typing loads it in that pane).
    fn split_new(&mut self, side: Side) {
        let Some(a) = self.tabs.active() else { return };
        let mode = match self.mode() {
            SplitMode::Float => SplitMode::Tile,
            m => m,
        };
        if self.board.group_of(a).is_some_and(|g| self.board.members(g.id).len() >= mode.max_panes()) {
            if let Some(ui) = self.ui() {
                ui.set_notice("설정 > 화면 나누기에서 '자유'를 켜면 더 나눌 수 있어요".into());
            }
            return;
        }
        let id = self.open_tab(pages::NEWTAB, true, false);
        self.split_with(id, side);
        self.open_command(false);
    }

    fn ungroup(&mut self) {
        let Some(a) = self.tabs.active() else { return };
        if let Some(g) = self.board.group_of(a).map(|g| g.id) {
            self.board.ungroup(g);
            self.show_active();
            self.changed();
        }
    }

    /// A command from a tab's context menu: right, down, ungroup.
    fn tab_split(&mut self, id: TabId, cmd: &str) {
        match cmd {
            "right" => self.split_with(id, Side::Right),
            "pip" => self.pip_tab(id),
            "float" => {
                if self.board.float_of(id).is_some() {
                    self.unfloat_tab(id);
                } else {
                    self.float_tab(id, None, false);
                }
            }
            "down" => self.split_with(id, Side::Bottom),
            "ungroup" => {
                self.activate(id);
                self.ungroup();
            }
            // the X of a split group's row: every pane's tab (Space tabs go to sleep)
            "close-group" => {
                let ids = self.board.group_of(id).map(|g| self.board.members(g.id)).unwrap_or_else(|| vec![id]);
                for t in ids {
                    self.close_tab(t);
                }
            }
            _ => {}
        }
    }

    // ---- floating windows -----------------------------------------------------------

    /// A tab the main window can show instead of `except` (not floating).
    fn next_main(&self, except: TabId) -> Option<TabId> {
        let ok = |t: TabId| t != except && self.board.float_of(t).is_none();
        self.tabs.fallback(except).filter(|&t| ok(t)).or_else(|| self.tabs.list().iter().map(|t| t.id).find(|&t| ok(t)))
    }

    /// Tells the tab list which tabs are on screen (main window and floating windows).
    fn sync_shown(&mut self) {
        let now = self.now();
        let visible = self.board.visible(self.tabs.active());
        for a in self.tabs.set_shown(&visible, now) {
            self.act(a);
        }
    }

    /// The page area's top-left on screen (physical px) and the main window's scale.
    fn page_origin(&self) -> Option<(i32, i32, f32)> {
        let ui = self.ui()?;
        let (ox, oy) = platform::client_origin(ui.window())?;
        let (x, y, _, _, s) = self.content_px()?;
        Some((ox + x, oy + y, s))
    }

    /// Puts tab `id` in a window of its own. `rect`: page-area logical px (picture-in-picture:
    /// screen logical px); None = the default place.
    pub fn float_tab(&mut self, id: TabId, rect: Option<Rect>, pip: bool) {
        if self.tabs.get(id).is_none() {
            return;
        }
        if let Some(w) = self.floats.get(&id) {
            w.front();
            return;
        }
        let rect = match rect {
            Some(r) => r,
            None if pip => self.ui().and_then(|ui| platform::main_hwnd(ui.window())).map_or(
                Rect { x: 0., y: 0., w: 480., h: 270. },
                |h| crate::float::pip_default_rect(crate::float::work_area(h, self.page_origin().map_or(1.0, |o| o.2))),
            ),
            None => crate::float::default_rect(self.area()),
        };
        let title = self.tabs.get(id).map(|t| t.title.clone()).unwrap_or_default();
        let w = match FloatWin::open(id, &title, pip) {
            Ok(w) => w,
            Err(e) => {
                if let Some(ui) = self.ui() {
                    ui.set_notice(e.into());
                }
                return;
            }
        };
        let was_active = self.tabs.active() == Some(id);
        let pane = self.leave_group(id);
        self.board.float(id, rect, pip);
        self.floats.insert(id, w);
        self.place_float(id);
        if let Some(w) = self.floats.get(&id) {
            let _ = w.ui.show();
            w.when_ready(id);
        }
        if was_active {
            match pane.or_else(|| self.next_main(id)) {
                Some(n) => self.activate(n),
                None => self.blank_tab(),
            }
        } else {
            self.show_active();
        }
        self.sync_shown();
        self.refresh_tabs();
        self.changed();
    }

    /// Back into the main window (as the active tab).
    pub fn unfloat_tab(&mut self, id: TabId) {
        self.close_command();
        self.close_float(id);
        self.activate(id);
        self.sync_shown();
        self.changed();
    }

    /// Closes the floating window of `id`; its page goes back into the main window (hidden).
    fn close_float(&mut self, id: TabId) {
        if self.board.unfloat(id).is_some_and(|f| f.pip) {
            if let Some(p) = self.pages.get(&id) {
                p.eval("window.__axnoxPip && window.__axnoxPip.off()");
            }
        }
        let Some(w) = self.floats.remove(&id) else { return };
        if let Some(main) = self.ui().and_then(|ui| platform::main_hwnd(ui.window())) {
            for p in [self.pages.get(&id), self.parked.get(&id)].into_iter().flatten() {
                p.show(false);
                if let Err(e) = p.reparent(main.0 as isize) {
                    crate::log::line(&e);
                }
            }
        }
        let _ = w.ui.hide();
        self.refresh_tabs();
    }

    /// Picture-in-picture: the page's video in a small window over every other app. Looks
    /// for the video first (the page answers with `pip:found` or `pip:none`).
    pub fn pip_tab(&mut self, id: TabId) {
        if self.board.float_of(id).is_some_and(|f| f.pip) {
            if let Some(w) = self.floats.get(&id) {
                w.front();
            }
            return;
        }
        match self.pages.get(&id) {
            // one request at a time (a page that never answers can be asked again after 3 s)
            Some(p) if self.pip_pending.get(&id).is_none_or(|t| t.elapsed() > Duration::from_secs(3)) => {
                self.pip_pending.insert(id, Instant::now());
                p.eval(&format!("{}
window.__axnoxPip.on();", crate::webview::PIP_JS));
            }
            Some(_) => {}
            None => {
                if let Some(ui) = self.ui() {
                    ui.set_notice("이 페이지에서 영상을 찾지 못했습니다".into());
                }
            }
        }
    }

    fn pip_event(&mut self, id: TabId, cmd: &str) {
        // only answers to our own request, and the bar of a PIP window that exists
        let ok = match cmd {
            "found" | "none" => self.pip_pending.remove(&id).is_some_and(|t| t.elapsed() < Duration::from_secs(5)),
            _ => self.board.float_of(id).is_some_and(|f| f.pip),
        };
        if !ok {
            return;
        }
        match cmd {
            "found" => {
                if self.board.float_of(id).is_some_and(|f| !f.pip) {
                    // a floating window becomes picture-in-picture
                    self.close_float(id);
                }
                self.float_tab(id, None, true);
            }
            "none" => {
                if let Some(ui) = self.ui() {
                    ui.set_notice("이 페이지에서 영상을 찾지 못했습니다".into());
                }
            }
            "back" => self.unfloat_tab(id),
            "close" => {
                // X: stop watching; the tab stays in the list where it was
                if let Some(p) = self.pages.get(&id) {
                    p.eval("window.__axnoxPip && window.__axnoxPip.off(true)");
                }
                self.close_float(id);
                self.show_active();
                self.sync_shown();
                self.changed();
            }
            "drag" => {
                if let Some(w) = self.floats.get(&id) {
                    w.start_drag(None);
                }
            }
            _ => {}
        }
    }

    /// The floating window exists: page in, window owned (or top-most).
    fn float_ready(&mut self, id: TabId) {
        let Some(main) = self.ui().and_then(|ui| platform::main_hwnd(ui.window())) else { return };
        let Some(w) = self.floats.get(&id) else { return };
        w.attach(main);
        self.place_float(id);
        self.attach_page(id);
    }

    /// Moves the page of `id` into its floating window and fits it under the header.
    fn attach_page(&mut self, id: TabId) {
        let Some(w) = self.floats.get(&id) else { return };
        let (Some(h), Some((x, y, pw, ph))) = (w.hwnd(), w.page_px()) else { return };
        let Some(p) = self.pages.get_mut(&id) else { return };
        if let Err(e) = p.reparent(h.0 as isize) {
            crate::log::line(&e);
            return;
        }
        p.set_holes(vec![]);
        p.set_bounds(x, y, pw, ph, 0);
        lean::untrim(p);
        p.show(true);
    }

    /// Puts the window of `id` where the board says.
    fn place_float(&self, id: TabId) {
        let (Some(f), Some(w), Some((ox, oy, s))) = (self.board.float_of(id), self.floats.get(&id), self.page_origin()) else {
            return;
        };
        let r = f.rect;
        let p = |v: f32| (v * s).round() as i32;
        let (x, y) = if f.pip { (p(r.x), p(r.y)) } else { (ox + p(r.x), oy + p(r.y)) };
        w.set_rect_px(x, y, p(r.w), p(r.h));
    }

    /// The main window moved or changed size: floating windows keep their place in it
    /// (kept inside the page area when the setting says so).
    fn place_floats(&mut self) {
        let area = self.area();
        let confine = self.settings.float_confine;
        let ids: Vec<TabId> = self.board.floats().iter().filter(|f| !f.pip).map(|f| f.tab).collect();
        for id in ids {
            if confine && area.w > 0.0 {
                if let Some(f) = self.board.float_mut(id) {
                    f.rect = fit_float(f.rect, area, crate::float::MIN_W, crate::float::MIN_H);
                }
            }
            self.place_float(id);
        }
    }

    /// A command from a floating window.
    fn float_cmd(&mut self, id: TabId, cmd: &str) {
        match cmd {
            "ready" => self.float_ready(id),
            "move" => {
                self.board.raise(id);
                if let Some(w) = self.floats.get(&id) {
                    w.start_drag(None);
                }
            }
            "dock" => self.unfloat_tab(id),
            "close" => self.close_tab(id),
            "raise" => self.board.raise(id),
            "moved" => self.float_moved(id),
            c => {
                if let Some(edge) = c.strip_prefix("resize:").and_then(|e| e.parse().ok()) {
                    if let Some(w) = self.floats.get(&id) {
                        w.start_drag(Some(edge));
                    }
                }
            }
        }
    }

    /// The user moved or sized a floating window: remember where, refit the page.
    fn float_moved(&mut self, id: TabId) {
        let Some(w) = self.floats.get(&id) else { return };
        if let (Some((x, y, pw, ph)), Some(p)) = (w.page_px(), self.pages.get_mut(&id)) {
            p.set_bounds(x, y, pw, ph, 0);
        }
        let (Some((sx, sy, sw, sh)), Some((ox, oy, s))) = (w.rect_px(), self.page_origin()) else { return };
        let Some(pip) = self.board.float_of(id).map(|f| f.pip) else { return };
        let l = |v: i32| v as f32 / s;
        let r = if pip { Rect { x: l(sx), y: l(sy), w: l(sw), h: l(sh) } } else { Rect { x: l(sx - ox), y: l(sy - oy), w: l(sw), h: l(sh) } };
        let area = self.area();
        let fit = if !pip && self.settings.float_confine && area.w > 0.0 {
            fit_float(r, area, crate::float::MIN_W, crate::float::MIN_H)
        } else {
            r
        };
        let Some(f) = self.board.float_mut(id) else { return };
        let old = f.rect;
        f.rect = fit;
        if (fit.x - r.x).abs() > 1.0 || (fit.y - r.y).abs() > 1.0 || (fit.w - r.w).abs() > 1.0 || (fit.h - r.h).abs() > 1.0 {
            self.place_float(id);
        }
        if (old.x - fit.x).abs() > 1.0 || (old.y - fit.y).abs() > 1.0 || (old.w - fit.w).abs() > 1.0 || (old.h - fit.h).abs() > 1.0 {
            self.changed();
        }
    }

    fn close_overlays(&self) {
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_menu_open(false);
            ov.set_about_open(false);
            ov.set_tab_menu_id(-1);
            ov.set_sugg_open(false);
            // a panel that just opened by itself stays (the page takes focus right after)
            if self.dl_opened.elapsed() > Duration::from_millis(800) {
                ov.set_dl_open(false);
            }
        }
    }

    // ---- events ----------------------------------------------------------------------

    pub fn handle(&mut self, ev: Ev) {
        if !matches!(ev, Ev::Hole(..) | Ev::ContentChanged | Ev::Typing(_) | Ev::Tick) {
            crate::log::line(&format!("{ev:?}"));
        }
        match ev {
            Ev::Back => self.active_page().map_or((), Page::back),
            Ev::Forward => self.active_page().map_or((), Page::forward),
            Ev::Reload => self.active_page().map_or((), Page::reload),
            Ev::Stop => self.active_page().map_or((), Page::stop),
            Ev::NewTab => self.new_tab(),
            Ev::CloseTab(id) => self.close_tab(id),
            Ev::ActivateTab(id) => self.activate(id),
            Ev::MoveTab(id, i) => {
                self.tabs.move_to(id, i);
                self.refresh_tabs();
                self.changed();
            }
            Ev::PinTab(id, on) => {
                // a split group's row saves (or unsaves) every pane's tab
                let ids = self.board.group_of(id).map(|g| self.board.members(g.id)).unwrap_or_else(|| vec![id]);
                for t in ids {
                    self.tabs.set_pinned(t, on);
                }
                self.refresh_tabs();
                self.changed();
            }
            Ev::PlaceTab(id, i, pinned) => {
                self.place_row(id, i, pinned);
                self.changed();
            }
            Ev::RemoveTab(id) => self.remove_tab(id),
            Ev::Divider(i, pos, done) => self.drag_divider(i, pos, done),
            Ev::FloatCmd(id, cmd) => self.float_cmd(id, &cmd),
            Ev::MainMoved => self.place_floats(),
            Ev::TabSplit(id, cmd) => self.tab_split(id, &cmd),
            Ev::TabDragOver(id, x, y) => self.drag_over(id, x, y),
            Ev::TabDropPage(id, x, y) => self.drop_on_page(id, x, y),
            Ev::Submit(text) => self.submit(&text),
            Ev::Command(text, new) => self.command(&text, new),
            Ev::ChromeBlur => {
                // a blank new-tab page has nothing to click: its own focus on load must not
                // close the bar (PageEv::Focused hands focus back)
                if self.cmd_opened.elapsed() > Duration::from_millis(300) && !self.active_is_blank() {
                    self.close_command();
                }
                // a click in the page puts the open-at-start tab panel away (not the page's own
                // focus while starting up)
                if self.start.elapsed() > Duration::from_secs(3) {
                    if let Some(ui) = self.ui() {
                        ui.global::<Overlay>().set_peek_tabs(false);
                    }
                }
            }
            Ev::Typing(text) => {
                let list = self.history.as_ref().and_then(|h| h.suggest(&text, 8).ok()).unwrap_or_default();
                // deleting (Backspace over the filled-in part) never fills in again
                let deleting = text.len() <= self.last_typed.len() && self.last_typed.starts_with(&text);
                self.last_typed = text.clone();
                let fill = if deleting { None } else { axnox_browser::history::inline_completion(&text, &list) };
                if let Some(ui) = self.ui() {
                    let br = ui.global::<Bridge>();
                    br.set_suggestions(chrome::suggest_model(&list, &|u| self.icon_for(u)));
                    let fill = fill.unwrap_or_default();
                    br.set_completion_to(fill.len() as i32);
                    br.set_completion(fill.into());
                    br.set_completion_for(text.as_str().into());
                    br.set_completion_from(text.len() as i32);
                    br.set_completion_seq(br.get_completion_seq() + 1);
                }
            }
            Ev::AddressFocus(on) => {
                self.address_focused = on;
                if on {
                    // Windows keyboard focus is still in the page's window after a click on
                    // the chrome: hand it to the main window so typing reaches the address box.
                    if let Some(p) = self.active_page() {
                        p.focus_parent();
                    }
                }
                if !on {
                    self.refresh_chrome();
                    if let Some(p) = self.active_page() {
                        p.focus();
                    }
                }
            }
            Ev::Menu(cmd) => self.menu(&cmd),
            Ev::Hole(name, rect) => {
                match rect {
                    Some(r) => self.holes.insert(name, r),
                    None => self.holes.remove(&name),
                };
                self.layout();
            }
            Ev::ContentChanged => self.layout(),
            Ev::SideResized(w, floating) => {
                let mut s = self.settings.clone();
                match side_drag(w) {
                    SideDrag::Width(n) => s.sidebar_width = Some(n),
                    // narrower than the minimum: the sidebar becomes the slide-in panel
                    SideDrag::Collapse if !floating => s.compact = true,
                    SideDrag::Collapse => {}
                }
                self.apply_settings(s);
                // the drag may end at the same width: put the bar back to its saved size
                self.apply_layout();
            }
            Ev::DismissNotice => {
                if let Some(ui) = self.ui() {
                    ui.set_notice("".into());
                }
            }
            Ev::Key(id, k) => self.key(id, k),
            Ev::ChromeKey(k) => {
                let a = self.tabs.active().unwrap_or(TabId::MAX);
                self.key(a, k)
            }
            Ev::Page(id, pe) => self.page_event(id, pe),
            Ev::Dl(e) => self.download_event(e),
            Ev::DlCmd(cmd, id) => self.download_cmd(&cmd, id),
            Ev::SaveSession => self.save_session(),
            Ev::Minimized(on) => self.set_minimized(on),
            Ev::Remote(urls) => {
                // like typing it in the search bar: closes the bar, an empty new tab is reused
                for u in &urls {
                    self.command(u, true);
                }
                if let Some(h) = self.owner() {
                    platform::bring_to_front(h);
                }
            }
            Ev::Tick => {
                let p = self.settings.policy();
                let p = axnox_browser::tabs::Policy {
                    freeze_after_s: p.freeze_after_s / self.policy_scale,
                    discard_after_s: p.discard_after_s / self.policy_scale,
                };
                let acts = self.tabs.tick(self.now(), &p);
                if !acts.is_empty() {
                    for a in acts {
                        self.act(a);
                    }
                    self.refresh_tabs();
                }
            }
        }
    }

    fn submit(&mut self, text: &str) {
        let url = resolve_input(text, &self.settings.search);
        if url.is_empty() {
            return;
        }
        self.address_focused = false;
        match self.tabs.active() {
            Some(id) => {
                if let Some(t) = self.tabs.get_mut(id) {
                    t.url = url.clone();
                }
                match self.pages.get(&id) {
                    Some(p) => {
                        p.navigate(&url);
                        p.focus();
                    }
                    None => self.create_page(id, &url),
                }
                self.refresh_chrome();
            }
            None => {
                self.open_tab(&url, false, true);
            }
        }
    }

    fn menu(&mut self, cmd: &str) {
        match cmd {
            "newtab" => self.new_tab(),
            "reopen" => self.reopen(),
            "clear-temp" => self.clear_temporary(),
            "address" => self.focus_address(),
            "find" => {
                if let Some(p) = self.active_page() {
                    p.focus();
                    p.open_find();
                }
            }
            "devtools" => self.active_page().map_or((), Page::devtools),
            "settings" => self.open_settings(),
            "help" => self.open_internal(crate::pages::HELP),
"compact" => self.toggle_compact(),
            "fullscreen" => self.toggle_fullscreen(),
            "downloads" => self.show_downloads(true),
            "notices" => {
                if let Some(f) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("THIRD-PARTY-NOTICES.txt"))) {
                    if f.exists() {
                        platform::open_file(&f);
                    } else if let Some(ui) = self.ui() {
                        ui.set_notice("오픈소스 고지 파일이 없습니다 (설치본에만 들어 있습니다)".into());
                    }
                }
            }
            "tabside" => self.toggle_tab_side(),
            "packdir" => platform::open_folder(axnox_browser::pack::pack_dir()),
            "quit" => {
                if self.confirm_quit() {
                    self.shutdown();
                    let _ = slint::quit_event_loop();
                }
            }
            _ => {}
        }
    }

    fn open_settings(&mut self) {
        self.open_internal("axnox://settings");
    }

    /// An internal page: the tab that already shows it, or a new one.
    fn open_internal(&mut self, url: &str) {
        let existing = self.tabs.list().iter().find(|t| t.url == url).map(|t| t.id);
        match existing {
            Some(id) => self.activate(id),
            None => {
                self.open_tab(url, true, true);
            }
        }
    }

    fn key(&mut self, from: TabId, k: Shortcut) {
        // in a floating window, keys about "this tab" act on that window's tab
        if self.board.float_of(from).is_some() {
            match k {
                Shortcut::CloseTab => return self.close_tab(from),
                Shortcut::Pip => return self.pip_tab(from),
                Shortcut::SplitRight | Shortcut::SplitDown | Shortcut::Ungroup => return,
                _ => {}
            }
        }
        match k {
            Shortcut::NewTab => self.new_tab(),
            Shortcut::CloseTab => {
                if let Some(id) = self.tabs.active() {
                    self.close_tab(id);
                }
            }
            Shortcut::FocusAddress => self.focus_address(),
            Shortcut::NextTab => self.cycle(1),
            Shortcut::PrevTab => self.cycle(-1),
            Shortcut::Reopen => self.reopen(),
            Shortcut::TabAt(i) => {
                if let Some(id) = self.tabs.list().get(i).map(|t| t.id) {
                    self.activate(id);
                }
            }
            Shortcut::LastTab => {
                if let Some(id) = self.tabs.list().last().map(|t| t.id) {
                    self.activate(id);
                }
            }
            Shortcut::Settings => self.open_settings(),
            Shortcut::Help => self.open_internal(crate::pages::HELP),
            Shortcut::Compact => self.toggle_compact(),
            Shortcut::Fullscreen => self.toggle_fullscreen(),
            Shortcut::Downloads => self.show_downloads(true),
            Shortcut::SplitRight => self.split_new(Side::Right),
            Shortcut::SplitDown => self.split_new(Side::Bottom),
            Shortcut::Ungroup => self.ungroup(),
            Shortcut::Pip => {
                if let Some(a) = self.tabs.active() {
                    self.pip_tab(a);
                }
            }
        }
    }

    /// F11: the page fills the screen with the bars hidden; F11 again comes back.
    fn toggle_fullscreen(&mut self) {
        if let Some(ui) = self.ui() {
            let on = !ui.window().is_fullscreen();
            self.close_overlays();
            ui.set_fullscreen(on);
            ui.window().set_fullscreen(on);
        }
    }

    fn page_event(&mut self, id: TabId, pe: PageEv) {
        let now = self.now();
        let active = self.tabs.active() == Some(id);
        match pe {
            PageEv::Url(url) => {
                if let Some(t) = self.tabs.get_mut(id) {
                    t.url = url.clone();
                }
                if let Some(h) = self.history.as_ref().filter(|_| self.settings.save_history) {
                    let title = self.tabs.get(id).map(|t| t.title.clone()).unwrap_or_default();
                    let _ = h.visit(&url, &title, unix_now());
                }
                self.changed();
            }
            PageEv::Title(title) => {
                if !title.is_empty() {
                    self.popups.remove(&id);
                }
                if let Some(w) = self.floats.get(&id) {
                    w.ui.set_page_title(title.as_str().into());
                }
                if let Some(t) = self.tabs.get_mut(id) {
                    t.title = title.clone();
                    if let Some(h) = &self.history {
                        let _ = h.set_title(&t.url, &title);
                    }
                }
                self.changed();
            }
            PageEv::Favicon(bytes) => {
                let Some(key) = self.tabs.get(id).map(|t| chrome::icon_key(&t.url)) else { return };
                if !chrome::icon_file_ok(&key) {
                    return;
                }
                match chrome::decode_icon(&bytes) {
                    Some(img) => {
                        // kept on disk so sleeping and restored tabs show it after a restart
                        let dir = self.data.join("favicons");
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::fs::write(dir.join(format!("{key}.png")), &bytes);
                        self.icons.borrow_mut().insert(key, Some(img));
                    }
                    // an empty icon right after a navigation: keep what the site had before
                    None => return,
                }
                self.changed();
            }
            PageEv::Reveal => {
                if self.unpainted.remove(&id) {
                    self.reveal(id);
                }
                return;
            }
            PageEv::Loading(on) => {
                self.meta.entry(id).or_default().loading = on;
                if !on && self.unpainted.remove(&id) {
                    self.reveal(id);
                }
                if !on {
                    self.refresh_eco();
                }
            }
            PageEv::CheckHistory => {
                if let Some((back, forward)) = self.pages.get(&id).and_then(Page::history) {
                    let m = self.meta.entry(id).or_default();
                    m.back = back;
                    m.forward = forward;
                }
            }
            PageEv::History { back, forward } => {
                let m = self.meta.entry(id).or_default();
                m.back = back;
                m.forward = forward;
            }
            PageEv::NewWindow(url) => {
                let t = self.open_tab(&url, true, true);
                self.popups.insert(t, Instant::now());
                return;
            }
            PageEv::FullScreen(on) => {
                if active {
                    if let Some(ui) = self.ui() {
                        ui.set_fullscreen(on);
                        ui.window().set_fullscreen(on);
                    }
                }
            }
            PageEv::Audible(on) => self.tabs.set_audible(id, on, now),
            PageEv::Pip(cmd) => self.pip_event(id, &cmd),
            PageEv::FormDirty(on) => self.tabs.set_form_dirty(id, on, now),
            PageEv::Focused => {
                self.close_overlays();
                // the blank new-tab page took focus as it loaded: typing goes to the open bar
                let bar_open = self.ui().is_some_and(|ui| ui.global::<Overlay>().get_cmd_open());
                if bar_open && active && self.active_is_blank() {
                    if let Some(p) = self.pages.get(&id) {
                        p.focus_parent();
                    }
                }
                // a click in another pane of the split makes it the active tab
                if !active && self.shown.contains(&id) {
                    self.board.set_focus(id);
                    self.activate(id);
                }
                if self.board.float_of(id).is_some() {
                    self.board.raise(id);
                }
                return;
            }
            PageEv::Ipc(body) => {
                crate::settings_ipc::handle(self, id, &body);
                return;
            }
        }
        if active {
            self.refresh_chrome();
        } else {
            self.refresh_tabs();
        }
    }

    pub fn page(&self, id: TabId) -> Option<&Page> {
        self.pages.get(&id)
    }

    pub fn apply_settings(&mut self, s: Settings) {
        if s.download_dir != self.settings.download_dir {
            if let Some(p) = self.active_page() {
                dl::set_folder(&p.webview(), s.download_dir.as_deref());
            }
        }
        dl::set_ask(s.download_ask);
        if s.adblock != self.settings.adblock {
            if let Some(p) = self.active_page() {
                crate::adblock::sync(&p.webview(), crate::adblock::bundled_dir().as_deref(), s.adblock);
            }
        }
        if s.animations != self.settings.animations {
            if let Some(ui) = self.ui() {
                ui.global::<crate::Theme>().set_anim(if s.animations { 150 } else { 0 });
            }
        }
        // profile-wide: any page will do
        if let Some(p) = self.pages.values().next() {
            if s.page_theme != self.settings.page_theme {
                crate::webview::profile::set_color_scheme(&p.webview(), &s.page_theme);
            }
            if s.tracking != self.settings.tracking {
                crate::webview::profile::set_tracking(&p.webview(), &s.tracking);
            }
        }
        if s.zoom != self.settings.zoom {
            for p in self.pages.values() {
                p.set_zoom(s.zoom);
            }
        }
        let relayout = s.compact != self.settings.compact
            || s.tab_layout != self.settings.tab_layout
            || s.sidebar_width != self.settings.sidebar_width;
        self.settings = s;
        if relayout {
            self.apply_layout();
        }
        self.place_floats();
        if let Err(e) = save_json(&self.data.join("settings.json"), &self.settings) {
            if let Some(ui) = self.ui() {
                ui.set_notice(e.into());
            }
        }
    }

    /// Settings > 개인정보 > 인터넷 사용 기록 삭제. The engine part finishes later: `done(ok)`.
    pub fn clear_browsing(&mut self, history: bool, cookies: bool, cache: bool, downloads: bool, done: impl FnOnce(bool) + 'static) {
        let mut ok = true;
        if history {
            if let Some(h) = &self.history {
                ok &= h.clear().map_err(|e| crate::log::line(&e)).is_ok();
            }
        }
        if downloads {
            self.download_cmd("clear", 0);
        }
        match self.pages.values().next() {
            Some(p) => crate::webview::profile::clear_data(&p.webview(), cookies, cache, move |r| done(ok && r)),
            // no page yet: nothing of the engine's is loaded to clear from here
            None => done(ok && !(cookies || cache)),
        }
    }

    /// Closes every page before the window goes away.
    pub fn shutdown(&mut self) {
        self.save_session();
        // running downloads stop with the app: cancel them (removes the partial files)
        let running: Vec<u64> = self.dls.items.iter().filter(|r| r.state.active()).map(|r| r.id).collect();
        for id in running {
            dl::cancel(id);
            if let Some(r) = self.dls.get_mut(id) {
                r.state = DlState::Failed;
                r.reason = "앱이 닫혀 중단됨".into();
            }
        }
        self.save_downloads();
        self.parked.clear();
        for (_, w) in self.floats.drain() {
            let _ = w.ui.hide();
        }
        self.tick_timer.stop();
        self.save_timer.stop();
        self.pages.clear();
    }
}

impl Browser {
    // ---- downloads -------------------------------------------------------------------

    /// The folder downloads go to.
    pub fn download_dir(&self) -> Option<String> {
        self.settings.download_dir.clone().or_else(dl::system_folder)
    }

    pub fn owner(&self) -> Option<platform::Hwnd> {
        self.ui().and_then(|ui| platform::main_hwnd(ui.window()))
    }

    fn save_downloads(&self) {
        let _ = save_json(&self.data.join("downloads.json"), &self.dls);
    }

    fn check_missing(&mut self) {
        self.missing = self
            .dls
            .items
            .iter()
            .filter(|r| r.state == DlState::Done && !std::path::Path::new(&r.path).exists())
            .map(|r| r.id)
            .collect();
    }

    fn refresh_downloads(&self) {
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        let speeds = &self.speeds;
        let missing = &self.missing;
        br.set_downloads(chrome::download_model(&self.dls, &|id| speeds.get(&id).and_then(Speed::rate), &|id| missing.contains(&id)));
        br.set_dl_active(self.dls.active() as i32);
        br.set_dl_progress(self.dls.overall().unwrap_or(-1.0));
        if self.dls.items.is_empty() {
            ui.global::<Overlay>().set_dl_open(false);
        }
    }

    /// Opens the panel at the page's top right corner (`toggle`: closes it if open).
    fn show_downloads(&mut self, toggle: bool) {
        let Some(ui) = self.ui() else { return };
        let ov = ui.global::<Overlay>();
        if toggle && ov.get_dl_open() {
            ov.set_dl_open(false);
            return;
        }
        ov.set_dl_x(ui.get_cx() + ui.get_cw() - 8.0);
        ov.set_dl_y(ui.get_cy() + 8.0);
        ov.set_menu_open(false);
        self.check_missing();
        self.refresh_downloads();
        self.dl_opened = Instant::now();
        ov.set_dl_open(true);
    }

    /// A download is over (done, failed, cancelled): its tab may sleep or close again.
    fn download_over(&mut self, id: u64) {
        self.speeds.remove(&id);
        let Some(tab) = self.dl_tab.remove(&id) else { return };
        if self.dl_tab.values().any(|&t| t == tab) {
            return;
        }
        self.tabs.set_downloading(tab, false, self.now());
        self.parked.remove(&tab);
    }

    fn download_event(&mut self, e: DlEv) {
        match e {
            DlEv::Started { id, tab, url, path, total } => {
                self.dls.add(Record { id, url, path, total, started: unix_now(), ..Default::default() });
                self.speeds.insert(id, Speed::default());
                self.dl_tab.insert(id, tab);
                self.tabs.set_downloading(tab, true, self.now());
                // a link opened a new tab only to download: that empty tab goes away
                let popup = self.popups.get(&tab).is_some_and(|t| t.elapsed() < Duration::from_secs(30));
                if popup && self.tabs.get(tab).is_some_and(|t| t.title.is_empty()) {
                    self.remove_tab(tab);
                }
                self.save_downloads();
                if !self.settings.download_ask {
                    self.show_downloads(false);
                } else {
                    self.refresh_downloads();
                }
            }
            DlEv::Ask(id) => {
                let start = self.dls.get(id).map(|r| r.path.clone()).unwrap_or_default();
                match dl::ask_save_path(self.owner(), &start) {
                    Some(p) => {
                        dl::answer(id, Some(&p));
                        if let Some(r) = self.dls.get_mut(id) {
                            r.path = p;
                        }
                        self.save_downloads();
                        self.show_downloads(false);
                    }
                    None => {
                        dl::answer(id, None);
                        self.dls.items.retain(|r| r.id != id);
                        self.download_over(id);
                        self.save_downloads();
                        self.refresh_downloads();
                    }
                }
            }
            DlEv::Progress { id, received, total } => {
                let Some(r) = self.dls.get_mut(id) else { return };
                r.received = received;
                if total.is_some() {
                    r.total = total;
                }
                let t = self.start.elapsed().as_secs_f64();
                self.speeds.entry(id).or_default().sample(t, received);
                if self.dl_drawn.elapsed() >= Duration::from_millis(250) {
                    self.dl_drawn = Instant::now();
                    self.refresh_downloads();
                }
            }
            DlEv::State { id, state, reason, path, received, total } => {
                let Some(r) = self.dls.get_mut(id) else {
                    self.download_over(id);
                    return;
                };
                r.state = state;
                r.reason = reason;
                r.received = received;
                if total.is_some() {
                    r.total = total;
                }
                if !path.is_empty() {
                    r.path = path;
                }
                if !state.active() {
                    self.download_over(id);
                    // a failed one keeps its operation: "retry" may resume it
                    if state != DlState::Failed {
                        dl::forget(id);
                    }
                }
                self.missing.remove(&id);
                self.save_downloads();
                self.refresh_downloads();
            }
        }
    }

    fn download_cmd(&mut self, cmd: &str, id: u64) {
        let path = self.dls.get(id).map(|r| r.path.clone()).unwrap_or_default();
        match cmd {
            "open" => {
                if std::path::Path::new(&path).exists() {
                    platform::open_file(std::path::Path::new(&path));
                    if let Some(ui) = self.ui() {
                        ui.global::<Overlay>().set_dl_open(false);
                    }
                } else {
                    self.missing.insert(id);
                }
            }
            "folder" => dl::show_in_folder(&path),
            "pause" => dl::pause(id),
            "resume" => {
                if !dl::resume(id) {
                    self.download_cmd("retry", id);
                    return;
                }
            }
            "cancel" => dl::cancel(id),
            "retry" => {
                if dl::resume(id) {
                    return;
                }
                let Some(url) = self.dls.get(id).map(|r| r.url.clone()) else { return };
                dl::forget(id);
                self.dls.items.retain(|r| r.id != id);
                // asking the page for the file again starts a new download
                match self.active_page() {
                    Some(p) if !url.is_empty() => p.navigate(&url),
                    _ if !url.is_empty() => {
                        self.open_tab(&url, false, false);
                    }
                    _ => {}
                }
                self.save_downloads();
            }
            "remove" => {
                if self.dls.remove(id) {
                    dl::forget(id);
                    self.save_downloads();
                }
            }
            "clear" => {
                for r in self.dls.items.iter().filter(|r| !r.state.active()) {
                    dl::forget(r.id);
                }
                self.dls.clear_finished();
                self.save_downloads();
            }
            "dir" => platform::open_folder(self.download_dir().map(PathBuf::from)),
            "panel" => {
                self.dl_opened = Instant::now();
                self.check_missing();
            }
            _ => {}
        }
        self.refresh_downloads();
    }

    /// False (and a warning) the first time the window closes while downloads run.
    pub fn confirm_quit(&mut self) -> bool {
        let n = self.dls.active();
        if n == 0 || self.quit_armed.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) {
            return true;
        }
        self.quit_armed = Some(Instant::now());
        if let Some(ui) = self.ui() {
            ui.set_notice(format!("다운로드 {n}개가 진행 중입니다 — 8초 안에 한 번 더 닫으면 취소하고 종료합니다").into());
        }
        false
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
