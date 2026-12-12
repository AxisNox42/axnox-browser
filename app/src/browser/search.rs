//! The center search bar.
use super::*;

impl Browser {
    /// Shows the center search bar. `new`: accepting opens a new tab (unless the active tab
    /// is a blank new-tab page, which is used instead); else it navigates the active tab.
    pub(super) fn open_command(&mut self, new: bool) {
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
        ov.set_cmd_peek(true);
        ov.set_menu_open(false);
        ov.set_dl_open(false);
    }

    pub(super) fn close_command(&mut self) {
        let Some(ui) = self.ui() else { return };
        let ov = ui.global::<Overlay>();
        if ov.get_cmd_open() {
            ov.set_cmd_open(false);
            self.address_focused = false;
            self.refresh_chrome();
        }
    }

    pub(super) fn command(&mut self, text: &str, new: bool) {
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

    /// Ctrl+L, F6, Alt+D, a click on the address: the center bar with this page's address.
    pub(super) fn focus_address(&mut self) {
        self.open_command(false);
    }

    pub(super) fn submit(&mut self, text: &str) {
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

    /// Suggestions for what is in the search bar, and the rest of the most likely address.
    pub(super) fn suggest(&mut self, text: &str) {
        let list = self.history.as_ref().and_then(|h| h.suggest(text, tuning::SUGGESTIONS).ok()).unwrap_or_default();
        // deleting (Backspace over the filled-in part) never fills in again
        let deleting = text.len() <= self.last_typed.len() && self.last_typed.starts_with(text);
        self.last_typed = text.to_string();
        let fill = if deleting { None } else { inline_completion(text, &list) }.unwrap_or_default();
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        br.set_suggestions(chrome::suggest_model(&list, &|u| self.icon_for(u)));
        br.set_completion_to(fill.len() as i32);
        br.set_completion(fill.into());
        br.set_completion_for(text.into());
        br.set_completion_from(text.len() as i32);
        br.set_completion_seq(br.get_completion_seq() + 1);
    }

    /// The search bar took or gave up the keyboard.
    pub(super) fn address_focus(&mut self, on: bool) {
        self.address_focused = on;
        if on {
            // Windows keyboard focus is still in the page's window after a click on the
            // chrome: hand it to the main window so typing reaches the bar.
            if let Some(p) = self.active_page() {
                p.focus_parent();
            }
        } else {
            self.refresh_chrome();
            if let Some(p) = self.active_page() {
                p.focus();
            }
        }
    }

    /// The main window lost the keyboard (a click in the page).
    pub(super) fn chrome_blur(&mut self) {
        // a blank new-tab page has nothing to click: its own focus on load must not close
        // the bar (PageEv::Focused hands focus back)
        if self.cmd_opened.elapsed() > tuning::SEARCH_GRACE && !self.active_is_blank() {
            self.close_command();
        }
        // a click in the page puts the open-at-start tab panel away (not the page's own
        // focus while starting up)
        if self.start.elapsed() > tuning::START_GRACE {
            if let Some(ui) = self.ui() {
                ui.global::<Overlay>().set_peek_tabs(false);
                ui.global::<Overlay>().set_cmd_peek(false);
            }
        }
    }

    /// Links from other apps: like typing them in the search bar (closes it, uses an empty
    /// new tab).
    pub(super) fn open_links(&mut self, urls: &[String]) {
        for u in urls {
            self.command(u, true);
        }
        if let Some(h) = self.owner() {
            platform::bring_to_front(h);
        }
    }
}
