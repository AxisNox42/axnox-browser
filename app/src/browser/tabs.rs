//! Opening, showing, sleeping and closing tabs.
use super::*;

impl Browser {
    pub(super) fn create_page(&mut self, id: TabId, url: &str) {
        self.create_page_at(id, Some(url));
    }

    /// `url` None: an empty page, for a popup the engine loads itself.
    pub(super) fn create_page_at(&mut self, id: TabId, url: Option<&str>) {
        let Some(ui) = self.ui() else { return };
        let first = self.engine.borrow().is_new();
        let Some(hwnd) = platform::main_hwnd(ui.window()) else {
            crate::log::line("create_page: no window handle");
            return;
        };
        crate::log::line(&format!("create_page {id} {}", url.map(chrome::icon_key).unwrap_or_default()));
        let created = Page::create(&mut self.engine.borrow_mut(), &platform::Parent(hwnd), id, url, self.private);
        match created {
            Ok(p) => {
                if first {
                    #[cfg(target_os = "macos")]
                    crate::adblock::sync(&p.webview(), crate::adblock::bundled_dir().as_deref(), self.settings.adblock);
                    self.ext_start(&p);
                    dl::set_folder(&p.webview(), self.settings.download_dir.as_deref());
                    crate::webview::profile::set_tracking(&p.webview(), &self.settings.tracking);
                }
                // every new view sets the profile's color scheme to dark: put the choice back
                crate::webview::profile::set_color_scheme(&p.webview(), &self.settings.page_theme);
                #[cfg(all(windows, feature = "cef"))]
                p.start_dark();
                if self.settings.zoom != 100 {
                    p.set_zoom(self.settings.zoom);
                }
                if self.tabs.get(id).is_some_and(|t| t.muted) {
                    p.set_muted(true);
                }
                self.pages.insert(id, p);
                self.unpainted.insert(id);
                self.loading_start(id);
                Timer::single_shot(tuning::REVEAL_AFTER, move || push(Ev::Page(id, PageEv::Reveal)));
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

    pub(super) fn duplicate_tab(&mut self, id: TabId) {
        if let Some(url) = self.tabs.get(id).map(|t| t.url.clone()) {
            self.activate(id);
            self.open_tab(&url, true, true);
        }
    }

    pub(super) fn set_muted(&mut self, id: TabId, muted: bool) {
        if let Some(t) = self.tabs.get_mut(id) {
            t.muted = muted;
        }
        if let Some(p) = self.pages.get(&id) {
            p.set_muted(muted);
        }
        self.refresh_tabs();
    }

    pub(super) fn toggle_mute(&mut self, id: TabId) {
        if let Some(muted) = self.tabs.get(id).map(|t| !t.muted) {
            self.set_muted(id, muted);
        }
    }

    pub(super) fn active_is_blank(&self) -> bool {
        self.tabs.active().and_then(|a| self.tabs.get(a)).is_some_and(|t| pages::is_newtab(&t.url))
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

    pub(super) fn act(&mut self, a: Action) {
        crate::log::line(&format!("act {a:?}"));
        match a {
            Action::Restore(id) => {
                let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
                self.meta.remove(&id);
                if self.scrolls.get(&id).is_some_and(|(u, _)| *u == url) {
                    self.scroll_back.insert(id);
                }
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
                self.forget_popup(id);
                self.drop_page(id);
                self.unpainted.remove(&id);
                self.meta.remove(&id);
            }
        }
    }

    /// Closes a tab's page, or hides it until its downloads are done.
    pub(super) fn drop_page(&mut self, id: TabId) {
        if let Some(p) = self.pages.remove(&id) {
            if self.dl_tab.values().any(|&t| t == id) {
                p.show(false);
                self.parked.insert(id, p);
            } else {
                drop(self.cover_closed(id, p));
            }
        }
    }

    /// Ctrl+W, the menu: a saved Space tab only goes to sleep, a one-time tab closes.
    /// (The X and middle click take any tab away: `remove_tab`.)
    pub fn close_tab(&mut self, id: TabId) {
        if self.tabs.get(id).is_some_and(|t| t.pinned) {
            self.sleep_tab(id);
        } else {
            self.remove_tab(id);
        }
    }

    /// Puts a Space tab to sleep (page closed, tab kept). The view moves to the top
    /// one-time tab, or a new tab.
    pub(super) fn sleep_tab(&mut self, id: TabId) {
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
    pub(super) fn clear_temporary(&mut self) {
        for id in self.tabs.clear_temporary() {
            self.forget_popup(id);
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
        let saved = self.tabs.get(id).is_some_and(|t| t.pinned);
        self.forget_popup(id);
        self.drop_page(id);
        self.unpainted.remove(&id);
        self.meta.remove(&id);
        self.scrolls.remove(&id);
        self.scroll_back.remove(&id);
        let was_active = self.tabs.active() == Some(id);
        let pane = self.leave_group(id).filter(|_| was_active);
        let mut next = self.tabs.close(id, self.now());
        if saved && was_active {
            // don't wake the Space tab next to it: go where a sleeping one would
            next = self.tabs.fallback(id);
        }
        match pane.or(next) {
            Some(next) => self.activate(next),
            None => self.blank_tab(),
        }
        self.changed();
    }

    pub(super) fn reopen(&mut self) {
        if let Some(id) = self.tabs.reopen_closed(self.now()) {
            self.activate(id);
        }
    }

    pub(super) fn cycle(&mut self, step: isize) {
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

    pub(super) fn active_page(&self) -> Option<&Page> {
        self.tabs.active().and_then(|a| self.pages.get(&a))
    }

    /// Moves a side-list row (a tab, or a whole split group) to row `row` of a section.
    pub(super) fn place_row(&mut self, id: TabId, row: usize, pinned: bool) {
        let ids: Vec<TabId> = match self.board.group_of(id) {
            Some(g) => {
                let set = self.board.members(g.id);
                self.tabs.list().iter().map(|t| t.id).filter(|t| set.contains(t)).collect()
            }
            None => vec![id],
        };
        let mut target_folder = None;
        let mut tab_row = row;
        if pinned && !self.settings.tabs_top() && !self.folders.is_empty() {
            let (space_rows, _) = self.space_display(true);
            match space_rows.get(row) {
                Some(view::SpaceRow::Folder(fid)) => {
                    target_folder = Some(*fid);
                    if let Some(f) = self.folders.iter_mut().find(|f| f.id == *fid) {
                        f.open = true;
                    }
                }
                Some(view::SpaceRow::Tab(_, fid)) => target_folder = *fid,
                None => target_folder = None,
            }
            tab_row = space_rows.iter().take(row).filter(|r| matches!(r, view::SpaceRow::Tab(..))).count();
        }
        let board = &self.board;
        self.tabs.place_block(&ids, tab_row, pinned, &|t| board.group_of(t).map(|g| g.id));
        for &tid in &ids {
            self.tabs.set_folder(tid, if pinned { target_folder } else { None });
        }
        self.refresh_tabs();
        self.changed();
    }

    pub fn page(&self, id: TabId) -> Option<&Page> {
        self.pages.get(&id)
    }

    /// Tabs hidden long enough are frozen, later closed (the tab stays).
    pub(super) fn tick(&mut self) {
        let p = self.settings.policy();
        let p = Policy {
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

    /// The tab to close first when Lutra uses too much memory, and how long it was unseen.
    pub fn idle_longest(&self) -> Option<(u64, TabId)> {
        self.tabs.idle_longest(self.now(), tuning::MEMORY_MIN_IDLE_S / self.policy_scale)
    }

    pub fn discard_for_memory(&mut self, id: TabId) {
        if let Some(a) = self.tabs.unload(id, self.now()) {
            self.act(a);
            self.refresh_tabs();
        }
    }

    /// The tabs a row of the side list stands for: a split group's panes, or the tab.
    pub(super) fn row_tabs(&self, id: TabId) -> Vec<TabId> {
        self.board.group_of(id).map(|g| self.board.members(g.id)).unwrap_or_else(|| vec![id])
    }

    /// Saves a row's tabs in the Space, or takes them out.
    pub(super) fn save_in_space(&mut self, id: TabId, on: bool) {
        for t in self.row_tabs(id) {
            self.tabs.set_pinned(t, on);
        }
        self.refresh_tabs();
        self.changed();
    }

    /// The X of a split group's row: every pane's tab.
    pub(super) fn close_group(&mut self, id: TabId) {
        for t in self.row_tabs(id) {
            self.remove_tab(t);
        }
    }

    /// A dragged tab was let go: in the Space, among the one-time tabs, or on the page.
    pub(super) fn drop_tab(&mut self, d: TabDrag) {
        crate::dropguide::hide();
        let page = self.page_rect();
        match d.list.target(page, d.x, d.y, d.at) {
            Target::Page => self.drop_on_page(d.id, d.x - page.x, d.y - page.y),
            Target::Space(row) => self.place_row(d.id, row, true),
            Target::Temporary(row) => self.place_row(d.id, row, false),
            Target::Strip(i) => {
                self.tabs.move_to(d.id, i.min(self.tabs.list().len().saturating_sub(1)));
                self.refresh_tabs();
                self.changed();
            }
        }
    }
}
