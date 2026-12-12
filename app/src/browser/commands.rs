//! Menu commands and shortcuts.
use super::*;

impl Browser {
    /// A row of the main menu.
    pub(super) fn menu(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::NewTab => self.new_tab(),
            Cmd::Reopen => self.reopen(),
            Cmd::Downloads => self.show_downloads(true),
            Cmd::Extensions => self.open_internal(pages::EXTENSIONS),
            Cmd::Find => self.open_find(),
            Cmd::DevTools => self.active_page().map_or((), Page::devtools),
            Cmd::Compact => self.toggle_compact(),
            Cmd::TabSide => self.toggle_tab_side(),
            Cmd::Fullscreen => self.toggle_fullscreen(),
            Cmd::Help => self.open_internal(pages::HELP),
            Cmd::News => self.open_internal(pages::NEWS),
            Cmd::Settings => self.open_settings(),
            Cmd::PackDir => platform::open_folder(lepton::pack::pack_dir()),
            Cmd::About => {
                if let Some(ui) = self.ui() {
                    ui.global::<Overlay>().set_about_open(true);
                }
            }
            Cmd::Quit => {
                if self.confirm_quit() {
                    self.shutdown();
                    let _ = slint::quit_event_loop();
                }
            }
        }
    }

    /// A row of a tab's context menu.
    pub(super) fn tab_menu(&mut self, id: TabId, cmd: TabCmd) {
        match cmd {
            TabCmd::Save(on) => self.save_in_space(id, on),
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
}
