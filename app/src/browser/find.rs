//! Find in page for engines without a find bar of their own (CEF): the bar is drawn by the
//! browser over the page's top right corner and the page highlights what it finds.
use super::*;

impl Browser {
    /// Ctrl+F or the menu: opens the bar on the active tab (or puts the keyboard back in it).
    pub(super) fn open_find(&mut self) {
        let Some(id) = self.tabs.active() else { return };
        let Some(p) = self.pages.get(&id) else { return };
        if !p.own_find() {
            p.focus();
            p.open_find();
            return;
        }
        let Some(ui) = self.ui() else { return };
        // the pane the page is in (split views have several)
        let area = self.area();
        let r = panes::place(&self.board, id, area).into_iter().find(|(t, _)| *t == id).map(|(_, r)| r).unwrap_or(area);
        if self.find_tab.is_some_and(|t| t != id) {
            self.close_find();
        }
        self.close_page_menu(false);
        let Some(p) = self.pages.get(&id) else { return };
        let ov = ui.global::<Overlay>();
        ov.set_find_x(ui.get_cx() + r.x + r.w - 8.0);
        ov.set_find_y(ui.get_cy() + r.y + 8.0);
        p.focus_parent();
        p.eval("window.__leptonFind=1");
        if self.find_tab == Some(id) {
            ov.set_find_focus(ov.get_find_focus() + 1);
            return;
        }
        self.find_tab = Some(id);
        self.find_at = 0;
        ov.set_find_count("".into());
        ov.set_find_open(true);
        // the text from last time is shown selected: search it again at once
        let text = ov.get_find_text().to_string();
        if !text.is_empty() {
            p.find(&text, true, false);
            self.find_fresh = true;
        }
    }

    pub(super) fn find_text(&mut self, text: &str) {
        let Some(p) = self.find_tab.and_then(|t| self.pages.get(&t)) else { return };
        p.find(text, true, false);
        self.find_fresh = !text.is_empty();
        self.find_at = 0;
        if text.is_empty() {
            if let Some(ui) = self.ui() {
                ui.global::<Overlay>().set_find_count("".into());
            }
        }
    }

    /// ↓ / ↑ (Enter, Shift+Enter, F3): the next or previous match. F3 in a page without the
    /// bar opens it.
    pub(super) fn find_step(&mut self, forward: bool) {
        let Some(ui) = self.ui() else { return };
        let Some(id) = self.find_tab else {
            if self.active_page().is_some_and(Page::own_find) {
                self.open_find();
            }
            return;
        };
        let text = ui.global::<Overlay>().get_find_text().to_string();
        if let (Some(p), false) = (self.pages.get(&id), text.is_empty()) {
            self.find_fresh = false;
            p.find(&text, forward, true);
        }
    }

    /// The bar closed (Esc, X): the highlights go and the keyboard goes back to the page.
    pub(super) fn find_closed(&mut self) {
        let Some(id) = self.find_tab.take() else { return };
        if let Some(p) = self.pages.get(&id) {
            p.stop_find();
            p.eval("window.__leptonFind=0");
            if self.tabs.active() == Some(id) {
                p.focus();
            }
        }
    }

    /// Closes the bar from the browser's side (another tab, another page).
    pub(super) fn close_find(&mut self) {
        if let Some(ui) = self.ui() {
            ui.global::<Overlay>().set_find_open(false);
        }
        if let Some(id) = self.find_tab.take() {
            if let Some(p) = self.pages.get(&id) {
                p.stop_find();
                p.eval("window.__leptonFind=0");
            }
        }
    }

    /// A click in the page wiped the highlights (Chromium does that): mark the matches again.
    pub(super) fn find_again(&mut self, id: TabId) {
        if self.find_tab != Some(id) {
            return;
        }
        let Some(ui) = self.ui() else { return };
        let text = ui.global::<Overlay>().get_find_text().to_string();
        if let (Some(p), false) = (self.pages.get(&id), text.is_empty()) {
            self.find_fresh = false;
            p.refind(&text);
        }
    }

    pub(super) fn found(&mut self, id: TabId, at: i32, of: i32) {
        if self.find_tab != Some(id) {
            return;
        }
        // a new search only marks the matches: go to the first, as other browsers do
        if self.find_fresh && of > 0 {
            self.find_fresh = false;
            if at == 0 {
                return self.find_step(true);
            }
        }
        // marked again after a click: the engine forgets which match was shown
        let at = if at == 0 && of > 0 { self.find_at.min(of) } else { at };
        self.find_at = at;
        if let Some(ui) = self.ui() {
            ui.global::<Overlay>().set_find_count(format!("{at}/{of}").into());
        }
    }

    /// The bar belongs to one tab: it closes when another is shown.
    pub(super) fn check_find(&mut self) {
        if self.find_tab.is_some_and(|t| self.tabs.active() != Some(t) || !self.pages.contains_key(&t)) {
            self.close_find();
        }
    }
}
