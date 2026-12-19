//! Switching tabs without a gap: the page that leaves the screen stays ("cover") until the
//! next one, shown outside the window's edge first, has drawn and moves into its place. Otherwise the card's empty background
//! flashes on every switch. Windows engines only; WebKit draws in step with the window.
use super::*;

#[derive(Default)]
pub(super) struct Cover {
    /// Tabs that left the screen but are still drawn in their place.
    tabs: Vec<TabId>,
    /// Pages of closed or sleeping tabs, held only as a cover. Dropped when it ends.
    closed: Vec<(Page, Rect)>,
    /// Shown tabs that have not drawn yet.
    waiting: HashSet<TabId>,
    /// Counts switches: an answer or time limit of an earlier switch must not end this one.
    seq: u32,
    /// The next page is in its place, under the cover, which goes after `tuning::COVER_OVERLAP`.
    settled: bool,
    /// Where each page was last placed (logical, in the page area).
    pub(super) placed: HashMap<TabId, Rect>,
}

/// Runs in the page once it is visible: two frames later it has drawn.
fn painted_js(seq: u32) -> String {
    format!("requestAnimationFrame(()=>requestAnimationFrame(()=>window.ipc&&window.ipc.postMessage('painted:{seq}')))")
}
const PAUSE_JS: &str = "document.querySelectorAll('video,audio').forEach(m=>m.pause())";

impl Browser {
    /// The page of `id` is on the screen and has drawn.
    fn drawn(&self, id: TabId) -> bool {
        cfg!(windows)
            && !self.minimized
            && self.shown.contains(&id)
            && self.board.float_of(id).is_none()
            && !self.unpainted.contains(&id)
            && !self.cover.waiting.contains(&id)
    }

    /// Takes the page of a closing tab as a cover; gives it back if it can't be one.
    pub(super) fn cover_closed(&mut self, id: TabId, p: Page) -> Option<Page> {
        if !self.drawn(id) {
            return Some(p);
        }
        let Some(r) = self.cover.placed.get(&id).copied() else { return Some(p) };
        p.eval(PAUSE_JS);
        self.cover.closed.push((p, r));
        // in case no switch follows
        Timer::single_shot(tuning::REVEAL_AFTER + tuning::COVER_MAX, move || push(Ev::Page(id, PageEv::Painted(0))));
        None
    }

    /// `self.shown` is about to become `want`: pages that leave either hide or turn into covers.
    pub(super) fn cover_switch(&mut self, want: &[TabId]) {
        for t in self.shown.clone() {
            if want.contains(&t) || !self.pages.contains_key(&t) {
                continue;
            }
            if self.drawn(t) {
                self.cover.tabs.push(t);
            } else {
                self.hide_page(t);
            }
        }
        let mut waiting = HashSet::new();
        for &t in want {
            let still = self.drawn(t) || self.cover.tabs.contains(&t);
            self.cover.tabs.retain(|&c| c != t);
            if !still && self.pages.contains_key(&t) {
                waiting.insert(t);
            }
        }
        // without a cover the next page is simply shown: nothing will report that it has drawn
        if self.cover.tabs.is_empty() && self.cover.closed.is_empty() {
            waiting.clear();
        }
        self.cover.waiting = waiting;
        self.cover.seq += 1;
        self.cover.settled = false;
    }

    /// Nothing to wait for (also after `shown` changed): the covers go away.
    pub(super) fn cover_check(&mut self) {
        let (pages, shown) = (&self.pages, &self.shown);
        self.cover.waiting.retain(|t| pages.contains_key(t) && shown.contains(t));
        if self.cover.waiting.is_empty() {
            self.cover_end();
        }
    }

    pub(super) fn cover_painted(&mut self, id: TabId, seq: u32) {
        // the fallback timer of a page that is still loading hidden doesn't count
        if seq == self.cover.seq && !self.unpainted.contains(&id) {
            self.cover.waiting.remove(&id);
            let covered = !self.cover.tabs.is_empty() || !self.cover.closed.is_empty();
            if covered && self.cover.waiting.is_empty() && !self.cover.settled {
                // moving in and dropping the cover at once shows the bare window for a frame
                self.cover.settled = true;
                self.settle_shown();
                Timer::single_shot(tuning::COVER_OVERLAP, move || push(Ev::Page(id, PageEv::Painted(seq))));
                return;
            }
        }
        self.cover_check();
    }

    fn settle_shown(&self) {
        for t in &self.shown {
            if let Some(p) = self.pages.get(t) {
                p.settle();
            }
        }
    }

    pub(super) fn cover_end(&mut self) {
        self.settle_shown();
        self.cover.waiting.clear();
        for t in std::mem::take(&mut self.cover.tabs) {
            if !self.shown.contains(&t) && self.board.float_of(t).is_none() {
                self.hide_page(t);
            }
        }
        self.cover.closed.clear();
    }

    fn hide_page(&self, id: TabId) {
        if let Some(p) = self.pages.get(&id) {
            p.show(false);
        }
        self.trim(id);
    }

    /// Shows a page: aside while there is a cover, until it says it has drawn.
    pub(super) fn cover_show(&self, id: TabId, p: &Page) {
        if !self.cover.waiting.contains(&id) || (self.cover.tabs.is_empty() && self.cover.closed.is_empty()) {
            p.settle();
            p.show(true);
            return;
        }
        p.show_aside();
        let seq = self.cover.seq;
        p.eval(&painted_js(seq));
        Timer::single_shot(tuning::COVER_MAX, move || push(Ev::Page(id, PageEv::Painted(seq))));
    }

    /// What the chrome draws over the page (search bar, panels) shows through the covers too.
    pub(super) fn cover_holes(&mut self, cut: impl Fn(Rect) -> Vec<[i32; 4]>) {
        for t in &self.cover.tabs {
            if let (Some(p), Some(r)) = (self.pages.get_mut(t), self.cover.placed.get(t)) {
                p.set_holes(cut(*r));
            }
        }
        for (p, r) in &mut self.cover.closed {
            p.set_holes(cut(*r));
        }
    }
}
