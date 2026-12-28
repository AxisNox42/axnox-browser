//! The loading view of a tab whose page has nothing to show yet. The chrome draws it in the page
//! area (`Bridge.loading-panes`), under the pages: a web page for it would need loading itself.
//! Pages that come quickly never get one (`tuning::LOADING_AFTER`): the last page simply stays
//! until the next one is there (see cover.rs).
use super::*;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Loading {
    /// Tabs with a loading view, until their page is in its place.
    tabs: HashSet<TabId>,
    /// New pages the server has not answered for, since when.
    unanswered: HashMap<TabId, Instant>,
}

/// A page is shown once loaded, or after `REVEAL_AFTER` if there is something to see: the
/// server has answered, or it took so long that whatever the engine has is better.
fn reveal_now(waited: Option<Duration>) -> bool {
    waited.is_none_or(|w| w >= tuning::ANSWER_MAX)
}

impl Browser {
    /// A new page starts loading.
    pub(super) fn loading_start(&mut self, id: TabId) {
        self.loading.unanswered.insert(id, Instant::now());
        self.loading_soon(id);
    }

    /// The server has answered: the page has an address of its own.
    pub(super) fn loading_answered(&mut self, id: TabId) {
        self.loading.unanswered.remove(&id);
    }

    /// `REVEAL_AFTER` has passed. False: nothing to show yet, asks again a little later.
    pub(super) fn loading_enough(&mut self, id: TabId) -> bool {
        // a window a page opened may stay without an address: its opener writes into it
        let since = self.loading.unanswered.get(&id).filter(|_| !self.popups.contains_key(&id));
        let ok = reveal_now(since.map(Instant::elapsed));
        if !ok {
            Timer::single_shot(tuning::ANSWER_AGAIN, move || push(Ev::Page(id, PageEv::Reveal)));
        }
        ok
    }

    /// `id` came on the screen without a page to show: its loading view comes in a moment.
    pub(super) fn loading_soon(&self, id: TabId) {
        Timer::single_shot(tuning::LOADING_AFTER, move || push(Ev::Page(id, PageEv::Slow)));
    }

    /// `LOADING_AFTER` has passed.
    pub(super) fn loading_slow(&mut self, id: TabId) {
        let blank = self.tabs.get(id).is_none_or(|t| pages::is_newtab(&t.url));
        if blank || !self.unpainted.contains(&id) || !self.shown.contains(&id) {
            return;
        }
        self.loading.tabs.insert(id);
        self.loading_show();
    }

    /// After a switch: a tab that already has its loading view shows it at once.
    pub(super) fn loading_switched(&mut self) {
        for t in self.shown.iter().filter(|t| self.unpainted.contains(t) && !self.loading.tabs.contains(t)) {
            self.loading_soon(*t);
        }
        self.loading_show();
    }

    /// Draws the views of the tabs on the screen and takes the last page away from over them.
    fn loading_show(&mut self) {
        self.loading_rows();
        if self.shown.iter().any(|t| self.unpainted.contains(t) && self.loading.tabs.contains(t)) {
            self.cover_hand_over();
        }
    }

    /// Views whose page is in its place (or gone) are over.
    pub(super) fn loading_done(&mut self) {
        let (pages, unpainted) = (&self.pages, &self.unpainted);
        self.loading.tabs.retain(|t| pages.contains_key(t) && unpainted.contains(t));
        self.loading.unanswered.retain(|t, _| pages.contains_key(t) && unpainted.contains(t));
        self.loading_rows();
    }

    pub(super) fn loading_rows(&self) {
        let Some(ui) = self.ui() else { return };
        let area = self.area();
        let rows: Vec<crate::LoadingBox> = self.tabs.active().map_or(vec![], |a| {
            panes::place(&self.board, a, area)
                .into_iter()
                .filter(|(t, _)| self.loading.tabs.contains(t))
                .filter_map(|(t, r)| {
                    let tab = self.tabs.get(t)?;
                    let icon = self.icon_for(&tab.url);
                    Some(crate::LoadingBox {
                        x: r.x,
                        y: r.y,
                        w: r.w,
                        h: r.h,
                        site: chrome::icon_key(&tab.url).into(),
                        badge: chrome::badge(&tab.url, &tab.title).into(),
                        has_icon: icon.is_some(),
                        icon: icon.unwrap_or_default(),
                    })
                })
                .collect()
        });
        let br = ui.global::<Bridge>();
        if let Some(m) = chrome::set_rows(br.get_loading_panes(), rows) {
            br.set_loading_panes(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_an_answer_but_not_forever() {
        assert!(reveal_now(None), "answered");
        assert!(!reveal_now(Some(tuning::REVEAL_AFTER)), "the server is still silent");
        assert!(reveal_now(Some(tuning::ANSWER_MAX)));
    }
}
