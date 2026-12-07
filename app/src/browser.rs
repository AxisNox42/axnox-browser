//! Ties the core tab list to the Slint chrome and the web pages.
use crate::events::{push, Ev, PageEv, Shortcut};
use crate::webview::{Engine, Page};
use crate::{chrome, lean, pages, platform, Bridge, MainWindow, Overlay};
use axnox_browser::history::History;
use axnox_browser::layout::{effective, side_drag, Layout, SideDrag};
use axnox_browser::omnibox::resolve_input;
use axnox_browser::store::{save_json, Session, SessionTab, Settings};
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
    data: PathBuf,
    holes: HashMap<String, [f32; 4]>,
    shown: Option<TabId>,
    start: Instant,
    policy_scale: u64,
    save_timer: Timer,
    tick_timer: Timer,
    address_focused: bool,
    pack_layout: Option<Layout>,
    /// Pages created but not loaded yet: kept hidden so the card never flashes white.
    unpainted: HashSet<TabId>,
    /// Site favicons by host (`chrome::icon_key`), shared by all tabs on that site.
    /// Loaded lazily from `<data>/favicons/<host>.png`; None = this host has no saved icon.
    icons: std::cell::RefCell<HashMap<String, Option<slint::Image>>>,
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
            shown: None,
            start: Instant::now(),
            policy_scale: o.policy_scale.max(1),
            save_timer: Timer::default(),
            tick_timer: Timer::default(),
            address_focused: false,
            pack_layout: o.pack_layout,
            unpainted: HashSet::new(),
            icons: Default::default(),
        };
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

    pub fn restore(&mut self, s: &Session) {
        let now = self.now();
        let ids: Vec<TabId> = s.tabs.iter().map(|t| self.tabs.open_discarded(&t.url, &t.title, t.pinned, now)).collect();
        match ids.get(s.active).or(ids.first()) {
            Some(&id) => self.activate(id),
            None => self.new_tab(),
        }
    }

    pub fn session(&self) -> Session {
        let list = self.tabs.list();
        Session {
            tabs: list.iter().map(|t| SessionTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned }).collect(),
            active: self.tabs.active().and_then(|a| list.iter().position(|t| t.id == a)).unwrap_or(0),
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
                }
                self.pages.insert(id, p);
                self.unpainted.insert(id);
                Timer::single_shot(REVEAL_AFTER, move || push(Ev::Page(id, PageEv::Reveal)));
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

    pub fn new_tab(&mut self) {
        self.open_tab(pages::NEWTAB, false, true);
        self.focus_address();
    }

    pub fn activate(&mut self, id: TabId) {
        let now = self.now();
        for a in self.tabs.activate(id, now) {
            self.act(a);
        }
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
                self.pages.remove(&id);
                self.unpainted.remove(&id);
                self.meta.remove(&id);
            }
        }
    }

    pub fn close_tab(&mut self, id: TabId) {
        self.pages.remove(&id);
        self.unpainted.remove(&id);
        self.meta.remove(&id);
        if self.shown == Some(id) {
            self.shown = None;
        }
        match self.tabs.close(id, self.now()) {
            Some(next) => self.activate(next),
            None => self.new_tab(),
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
        let id = list[((i + step) % n + n) as usize % n as usize].id;
        self.activate(id);
    }

    fn active_page(&self) -> Option<&Page> {
        self.tabs.active().and_then(|a| self.pages.get(&a))
    }

    /// Hides the previous page, shows the active one, and updates the chrome.
    fn show_active(&mut self) {
        let active = self.tabs.active();
        if self.shown != active {
            if let Some(prev) = self.shown.and_then(|s| self.pages.get(&s)) {
                prev.show(false);
            }
            self.shown = active;
            self.layout();
            if let Some(a) = active {
                self.reveal(a);
            }
        }
        self.refresh_chrome();
        self.refresh_eco();
    }

    /// Shows the page of `id` if it is the visible tab and has painted something.
    fn reveal(&self, id: TabId) {
        if self.shown != Some(id) || self.unpainted.contains(&id) {
            return;
        }
        if let Some(p) = self.pages.get(&id) {
            p.show(true);
            if !self.address_focused {
                p.focus();
            }
        }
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
            crate::eco::refresh(env, self.active_page().map(Page::webview));
        }
    }

    fn refresh_tabs(&self) {
        let Some(ui) = self.ui() else { return };
        let meta = &self.meta;
        let (icons, dir) = (&self.icons, self.data.join("favicons"));
        let model = chrome::tab_model(self.tabs.list(), &|id| meta.get(&id).is_some_and(|m| m.loading), &|url| {
            // the browser's own pages (new tab, settings) wear the app icon
            if url.starts_with("axnox://") {
                return chrome::app_icon();
            }
            let key = chrome::icon_key(url);
            if !chrome::icon_file_ok(&key) {
                return None;
            }
            icons
                .borrow_mut()
                .entry(key)
                .or_insert_with_key(|k| std::fs::read(dir.join(format!("{k}.png"))).ok().and_then(|b| chrome::decode_icon(&b)))
                .clone()
        });
        let br = ui.global::<Bridge>();
        br.set_tabs(model);
        br.set_active_id(self.tabs.active().map_or(-1, |a| a as i32));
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

    fn focus_address(&self) {
        if let Some(p) = self.active_page() {
            p.focus_parent();
        }
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_focus_address(ov.get_focus_address() + 1);
        }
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

    fn layout(&mut self) {
        let Some((x, y, w, h, s)) = self.content_px() else { return };
        let holes: Vec<[i32; 4]> = self
            .holes
            .values()
            .map(|[hx, hy, hw, hh]| {
                let l = (hx * s).round() as i32 - x;
                let t = (hy * s).round() as i32 - y;
                [l, t, (hw * s).round() as i32, (hh * s).round() as i32]
            })
            .collect();
        let radius = self.ui().map_or(0.0, |ui| ui.get_card_radius() * s).round() as i32;
        if let Some(p) = self.shown.and_then(|id| self.pages.get_mut(&id)) {
            p.set_bounds(x, y, w, h, radius);
            p.set_holes(holes);
        }
    }

    fn close_overlays(&self) {
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_menu_open(false);
            ov.set_about_open(false);
            ov.set_tab_menu_id(-1);
            ov.set_sugg_open(false);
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
                self.tabs.set_pinned(id, on);
                self.refresh_tabs();
                self.changed();
            }
            Ev::Submit(text) => self.submit(&text),
            Ev::Typing(text) => {
                let list = self.history.as_ref().and_then(|h| h.suggest(&text, 8).ok()).unwrap_or_default();
                if let Some(ui) = self.ui() {
                    ui.global::<Bridge>().set_suggestions(chrome::suggest_model(&list));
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
            Ev::Key(k) => self.key(k),
            Ev::Page(id, pe) => self.page_event(id, pe),
            Ev::SaveSession => self.save_session(),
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
            "find" => {
                if let Some(p) = self.active_page() {
                    p.focus();
                    platform::send_ctrl_key(b'F');
                }
            }
            "devtools" => self.active_page().map_or((), Page::devtools),
            "settings" => self.open_settings(),
            "compact" => self.toggle_compact(),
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
                self.save_session();
                let _ = slint::quit_event_loop();
            }
            _ => {}
        }
    }

    fn open_settings(&mut self) {
        let existing = self.tabs.list().iter().find(|t| t.url == "axnox://settings").map(|t| t.id);
        match existing {
            Some(id) => self.activate(id),
            None => {
                self.open_tab("axnox://settings", true, true);
            }
        }
    }

    fn key(&mut self, k: Shortcut) {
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
            Shortcut::Compact => self.toggle_compact(),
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
                if let Some(h) = &self.history {
                    let title = self.tabs.get(id).map(|t| t.title.clone()).unwrap_or_default();
                    let _ = h.visit(&url, &title, unix_now());
                }
                self.changed();
            }
            PageEv::Title(title) => {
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
            PageEv::History { back, forward } => {
                let m = self.meta.entry(id).or_default();
                m.back = back;
                m.forward = forward;
            }
            PageEv::NewWindow(url) => {
                self.open_tab(&url, true, true);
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
            PageEv::FormDirty(on) => self.tabs.set_form_dirty(id, on, now),
            PageEv::Focused => {
                self.close_overlays();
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
        if s.adblock != self.settings.adblock {
            if let Some(p) = self.active_page() {
                crate::adblock::sync(&p.webview(), crate::adblock::bundled_dir().as_deref(), s.adblock);
            }
        }
        let relayout = s.compact != self.settings.compact
            || s.tab_layout != self.settings.tab_layout
            || s.sidebar_width != self.settings.sidebar_width;
        self.settings = s;
        if relayout {
            self.apply_layout();
        }
        if let Err(e) = save_json(&self.data.join("settings.json"), &self.settings) {
            if let Some(ui) = self.ui() {
                ui.set_notice(e.into());
            }
        }
    }

    /// Closes every page before the window goes away.
    pub fn shutdown(&mut self) {
        self.save_session();
        self.tick_timer.stop();
        self.save_timer.stop();
        self.pages.clear();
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
