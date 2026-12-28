//! Menu commands and shortcuts.
use super::*;

impl Browser {
    /// A row of the main menu.
    pub(super) fn menu(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::NewTab => self.new_tab(),
            Cmd::NewWindow => push(Ev::OpenWindow { private: false }),
            Cmd::NewPrivateWindow => push(Ev::OpenWindow { private: true }),
            Cmd::SearchTabs => self.open_tab_search(),
            Cmd::Dual => {
                if let Some(a) = self.tabs.active() {
                    self.dual_tab(a);
                }
            }
            Cmd::Reopen => self.reopen(),
            Cmd::Downloads => self.show_downloads(true),
            Cmd::History => self.open_internal(pages::HISTORY),
            Cmd::Extensions => self.open_internal(pages::EXTENSIONS),
            Cmd::Find => self.open_find(),
            Cmd::DevTools => self.active_page().map_or((), Page::devtools),
            Cmd::Compact => self.toggle_compact(),
            Cmd::TabSide => self.toggle_tab_side(),
            Cmd::Fullscreen => self.toggle_fullscreen(),
            Cmd::SiteGestures => {
                if let Some(a) = self.tabs.active() {
                    self.toggle_site_gestures(a);
                }
            }
            Cmd::SiteDark => {
                if let Some(a) = self.tabs.active() {
                    self.toggle_site_dark(a);
                }
            }
            Cmd::Help => self.open_internal(pages::HELP),
            Cmd::News => self.open_internal(pages::NEWS),
            Cmd::Settings => self.open_settings(),
            Cmd::PackDir => platform::open_folder(lepton::pack::pack_dir()),
            Cmd::About => {
                if let Some(ui) = self.ui() {
                    ui.global::<Overlay>().set_about_open(true);
                }
            }
            Cmd::Quit => push(Ev::QuitAll),
        }
    }

    /// A row of a tab's context menu.
    pub(super) fn tab_menu(&mut self, id: TabId, cmd: TabCmd) {
        match cmd {
            TabCmd::Save(on) => self.save_in_space(id, on),
            TabCmd::Folder(fid) => self.move_to_folder(id, fid),
            TabCmd::Dual => self.dual_tab(id),
            TabCmd::Right => self.split_with(id, Side::Right),
            TabCmd::Down => self.split_with(id, Side::Bottom),
            TabCmd::Float => {
                if self.board.float_of(id).is_some() {
                    self.unfloat_tab(id);
                } else {
                    self.float_tab(id, None, false);
                }
            }
            TabCmd::Pip => self.pip_tab(id),
            TabCmd::Ungroup => {
                self.activate(id);
                self.ungroup();
            }
            TabCmd::Duplicate => self.duplicate_tab(id),
            TabCmd::Mute(on) => self.set_muted(id, on),
            TabCmd::Reload => {
                self.activate(id);
                if let Some(p) = self.pages.get(&id) {
                    p.reload();
                }
            }
            TabCmd::Close => self.close_tab(id),
            TabCmd::Delete => self.remove_tab(id),
        }
    }

    /// The open-source notices (about window).
    pub(super) fn open_notices(&self) {
        let file = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("THIRD-PARTY-NOTICES.txt")));
        match file {
            Some(f) if f.exists() => platform::open_file(&f),
            _ => self.notice("오픈소스 고지 파일이 없습니다 (설치본에만 들어 있습니다)"),
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.open_internal(pages::SETTINGS);
    }

    /// An internal page: the tab that already shows it, or a new one.
    pub(super) fn open_internal(&mut self, url: &str) {
        let existing = self.tabs.list().iter().find(|t| t.url == url).map(|t| t.id);
        match existing {
            Some(id) => self.activate(id),
            None => {
                self.open_tab(url, true, true);
            }
        }
    }

    /// A mouse gesture drawn on page `id`.
    pub(super) fn gesture(&mut self, id: TabId, a: lepton::gesture::Action) {
        use lepton::gesture::Action;
        // the other half of a split: what was drawn on is what it is about
        if self.tabs.active() != Some(id) {
            self.activate(id);
        }
        match a {
            Action::Back => self.active_page().map_or((), Page::back),
            Action::Forward => self.active_page().map_or((), Page::forward),
            Action::Reload => self.active_page().map_or((), Page::reload),
            Action::Home => {
                if let Some(p) = self.active_page() {
                    p.navigate(pages::NEWTAB);
                    self.open_command(true);
                }
            }
            Action::Top => self.scroll("top"),
            Action::Bottom => self.scroll("bottom"),
            Action::PageUp => self.scroll("up"),
            Action::PageDown => self.scroll("down"),
            Action::Duplicate => self.duplicate_tab(id),
            Action::Dual => self.dual_tab(id),
            Action::Maximize => {
                if let Some(ui) = self.ui().filter(|ui| !ui.window().is_fullscreen()) {
                    ui.window().set_maximized(!ui.window().is_maximized());
                }
            }
            Action::Minimize => {
                if let Some(ui) = self.ui() {
                    ui.window().set_minimized(true);
                }
            }
            Action::Nothing => {}
            Action::Key(k) => self.key(id, k),
        }
    }

    /// Scrolls the page (or the box in its middle that scrolls instead of it).
    fn scroll(&self, to: &str) {
        if let Some(p) = self.active_page() {
            p.eval(&format!("({})({to:?})", include_str!("../inject/scroll.js")));
        }
    }

    pub(super) fn key(&mut self, from: TabId, k: Shortcut) {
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
            Shortcut::NewWindow => push(Ev::OpenWindow { private: false }),
            Shortcut::NewPrivateWindow => push(Ev::OpenWindow { private: true }),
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
            Shortcut::Help => self.open_internal(pages::HELP),
            Shortcut::Compact => self.toggle_compact(),
            Shortcut::Fullscreen => self.toggle_fullscreen(),
            Shortcut::Downloads => self.show_downloads(true),
            Shortcut::History => self.open_internal(pages::HISTORY),
            Shortcut::SplitRight => self.split_new(Side::Right),
            Shortcut::SplitDown => self.split_new(Side::Bottom),
            Shortcut::Ungroup => self.ungroup(),
            Shortcut::Pip => {
                if let Some(a) = self.tabs.active() {
                    self.pip_tab(a);
                }
            }
            Shortcut::MuteTab => {
                if let Some(a) = self.tabs.active() {
                    self.toggle_mute(a);
                }
            }
            Shortcut::SearchTabs => self.open_tab_search(),
            Shortcut::Palette => self.open_palette(),
            Shortcut::Bookmark => self.toggle_bookmark(),
        }
    }

    pub(super) fn toggle_bookmark(&mut self) {
        let Some(id) = self.tabs.active() else { return };
        let Some(t) = self.tabs.get(id) else { return };
        let url = t.url.clone();
        let title = t.title.clone();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let added = self.bookmarks.toggle(&url, &title, now);
        if !self.private {
            let _ = save_json(&self.data.join(files::BOOKMARKS), &self.bookmarks);
        }
        if let Some(ui) = self.ui() {
            let msg = if added { "북마크에 추가했습니다" } else { "북마크에서 해제했습니다" };
            ui.set_notice(msg.into());
        }
    }
}
