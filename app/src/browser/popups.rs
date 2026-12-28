//! Windows opened by pages (sign-in popups): connected to the tab that opened them.
use super::*;

impl Browser {
    /// A page opened a new window: a new tab next to it, connected to it where possible.
    pub(super) fn open_popup(&mut self, from: TabId, url: &str, popup: Option<&crate::webview::Popup>) {
        let id = self.tabs.open(url, true, self.now());
        self.popups.insert(id, Instant::now());
        let Some(p) = popup else {
            self.create_page(id, url);
            self.activate(id);
            return;
        };
        if p.sized {
            self.openers.insert(id, from);
            self.keep_openers();
        }
        self.create_page_at(id, None);
        if let Some(page) = self.pages.get(&id) {
            if !p.adopt(page) {
                page.navigate(url);
            }
            // adopted: another view than the one made for the tab
            #[cfg(all(windows, feature = "cef"))]
            page.start_dark();
        }
        self.activate(id);
    }

    /// Tabs whose popup is still open must not be frozen or discarded.
    pub(super) fn keep_openers(&mut self) {
        let keep: Vec<TabId> = self.openers.values().copied().collect();
        self.tabs.set_kept(&keep, self.now());
    }

    /// A tab's page is gone: forget the popup it was or opened.
    pub(super) fn forget_popup(&mut self, id: TabId) {
        self.popups.remove(&id);
        let n = self.openers.len();
        self.openers.retain(|&t, &mut from| t != id && from != id);
        if self.openers.len() != n {
            self.keep_openers();
        }
    }

    /// The page called `window.close()`: its tab closes, back to the page that opened it.
    pub(super) fn close_by_page(&mut self, id: TabId) {
        if self.tabs.get(id).is_none() || !self.pages.contains_key(&id) {
            return;
        }
        let from = self.openers.get(&id).copied().filter(|&f| self.tabs.get(f).is_some());
        if let Some(f) = from.filter(|_| self.tabs.active() == Some(id)) {
            self.activate(f);
        }
        self.close_tab(id);
    }
}
