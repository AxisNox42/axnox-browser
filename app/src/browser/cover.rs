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
    /// With no page left as a cover: a picture of what the chrome shows there (the loading view).
    #[cfg(windows)]
    picture: Option<crate::curtain::Curtain>,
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
        // without a cover a page that has drawn before is simply shown; a new one still draws
        // out of sight, over nothing or its loading view
        if self.cover.tabs.is_empty() && self.cover.closed.is_empty() {
            let unpainted = &self.unpainted;
            waiting.retain(|t| cfg!(windows) && unpainted.contains(t));
        }
        self.cover.waiting = waiting;
        self.cover.seq += 1;
        #[cfg(windows)]
        {
            self.cover.picture = None;
        }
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
            if self.cover.waiting.is_empty() && !self.cover.settled {
                // moving in and dropping the cover at once shows the bare window for a frame
                self.cover.settled = true;
                #[cfg(windows)]
                if self.cover.picture.is_none() && self.cover.tabs.is_empty() && self.cover.closed.is_empty() {
                    self.cover.picture = self.chrome_picture();
                }
                self.settle_shown();
                Timer::single_shot(tuning::COVER_OVERLAP, move || push(Ev::Page(id, PageEv::Painted(seq))));
                return;
            }
        }
        self.cover_check();
    }

    fn settle_shown(&self) {
        // one that has not drawn yet stays out of sight until it is revealed
        for t in self.shown.iter().filter(|t| !self.unpainted.contains(t)) {
            if let Some(p) = self.pages.get(t) {
                p.settle();
            }
        }
    }

    pub(super) fn cover_end(&mut self) {
        self.settle_shown();
        self.cover.waiting.clear();
        self.cover_drop();
        self.loading_done();
    }

    /// Takes the covers away, whether or not the next page has drawn.
    pub(super) fn cover_drop(&mut self) {
        #[cfg(windows)]
        {
            self.cover.picture = None;
        }
        for t in std::mem::take(&mut self.cover.tabs) {
            if !self.shown.contains(&t) && self.board.float_of(t).is_none() {
                self.hide_page(t);
            }
        }
        self.cover.closed.clear();
    }

    /// The covers go and the chrome's own drawing takes their place (the loading view). Hiding a
    /// page shows its bare window for a frame: a picture of the view lies over it meanwhile.
    pub(super) fn cover_hand_over(&mut self) {
        if self.cover.tabs.is_empty() && self.cover.closed.is_empty() {
            return;
        }
        // first the picture, a moment later the pages under it, then the picture
        #[cfg(windows)]
        {
            self.cover.picture = self.chrome_picture();
            if self.cover.picture.is_some() {
                let seq = self.cover.seq;
                let win = self.win;
                Timer::single_shot(tuning::COVER_OVERLAP, move || push_win(win, Ev::CoverPicture(seq, true)));
                return;
            }
        }
        self.cover_drop();
    }

    /// The next step of `cover_hand_over`, unless there was another switch or the page is
    /// coming in by now (`cover_end` finishes then).
    pub(super) fn cover_picture_step(&mut self, seq: u32, drop_covers: bool) {
        #[cfg(windows)]
        if seq == self.cover.seq && !self.cover.settled {
            if drop_covers {
                let picture = self.cover.picture.take();
                self.cover_drop();
                self.cover.picture = picture;
                let win = self.win;
                Timer::single_shot(tuning::COVER_OVERLAP, move || push_win(win, Ev::CoverPicture(seq, false)));
            } else {
                self.cover.picture = None;
            }
        }
        #[cfg(not(windows))]
        let _ = (seq, drop_covers);
    }

    /// Whether the engine's GPU process may start over now as far as this window goes: its pages
    /// go blank for a moment, which a picture hides ([`Browser::hold_picture`]). Floating windows
    /// have none.
    #[cfg(all(windows, feature = "cef"))]
    pub fn can_hold_picture(&self) -> bool {
        self.minimized || (self.floats.is_empty() && self.cover.tabs.is_empty() && self.cover.closed.is_empty() && self.cover.picture.is_none())
    }

    /// Lays a picture of the page area over the pages; gone at the next change of the layout or
    /// with [`Browser::drop_picture`]. False: it could not be made.
    #[cfg(all(windows, feature = "cef"))]
    pub fn hold_picture(&mut self) -> bool {
        if self.minimized {
            return true;
        }
        self.held = (|| {
            let (x, y, w, h, s) = self.content_px()?;
            let ui = self.ui()?;
            let main = crate::platform::main_hwnd(ui.window())?;
            let shot = crate::curtain::window_picture(main)?;
            let c = crate::curtain::Curtain::new(main, &shot, [x, y, w, h], (ui.get_card_radius() * s).round() as i32)?;
            c.place(x, y);
            Some(c)
        })();
        self.held.is_some()
    }

    #[cfg(all(windows, feature = "cef"))]
    pub fn drop_picture(&mut self) {
        self.held = None;
    }

    /// The page area as the chrome draws it, in a window over the pages. Not with a split view:
    /// it would lie over the other panes' pages too.
    #[cfg(windows)]
    fn chrome_picture(&self) -> Option<crate::curtain::Curtain> {
        if self.shown.len() != 1 {
            return None;
        }
        let (x, y, w, h, s) = self.content_px()?;
        let ui = self.ui()?;
        let parent = crate::platform::main_hwnd(ui.window())?;
        let shot = ui.window().take_snapshot().ok()?;
        // taking the picture counts as drawing: have the window itself drawn again
        let b = ui.global::<Bridge>();
        b.set_redraw(!b.get_redraw());
        let c = crate::curtain::Curtain::new(parent, &shot, [x, y, w, h], (ui.get_card_radius() * s).round() as i32)?;
        c.place(x, y);
        Some(c)
    }

    fn hide_page(&self, id: TabId) {
        if let Some(p) = self.pages.get(&id) {
            p.show(false);
        }
        self.trim(id);
    }

    /// Shows a page: aside while there is a cover, until it says it has drawn.
    pub(super) fn cover_show(&self, id: TabId, p: &Page) {
        if !self.cover.waiting.contains(&id) {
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
    pub(super) fn cover_holes(&mut self, cut: impl Fn(Rect) -> Vec<[i32; 5]>) {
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
