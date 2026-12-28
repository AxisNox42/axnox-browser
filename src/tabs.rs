//! Tab list and lifecycle. Hidden tabs are frozen, then discarded, by [`Tabs::tick`].
//! Time is always passed in (seconds), so the core has no clock.
//!
//! The app calls [`Tabs::activate`] after `open`/`close`/`reopen_closed` to learn whether
//! the now-active tab needs [`Action::Thaw`] or [`Action::Restore`].

use std::sync::atomic::{AtomicU64, Ordering};

pub type TabId = u64;

/// Process-wide unique tab IDs so multiple windows never collide.
static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabState {
    /// Has a running page.
    Live,
    /// Page kept in memory but suspended.
    Frozen,
    /// Page closed; only url/title kept. Loads again when activated.
    Discarded,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub folder: Option<u64>,
    pub state: TabState,
    pub audible: bool,
    pub muted: bool,
    pub form_dirty: bool,
    /// A download from this page is running (closing its page would stop it).
    pub downloading: bool,
    /// When the tab last stopped being visible (or stopped being protected). `None` while active.
    pub hidden_since: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub freeze_after_s: u64,
    pub discard_after_s: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Freeze(TabId),
    Discard(TabId),
    Thaw(TabId),
    Restore(TabId),
}

const MAX_CLOSED: usize = 25;

#[derive(Debug, Default)]
pub struct Tabs {
    tabs: Vec<Tab>,
    active: Option<TabId>,
    /// Tabs on screen besides the active one (other split panes, floating windows).
    shown: Vec<TabId>,
    /// Tabs that must stay awake though hidden (their popup is still open).
    kept: Vec<TabId>,
    closed: Vec<(usize, Tab)>,
}

impl Tabs {
    pub fn new() -> Self {
        Tabs::default()
    }

    pub fn list(&self) -> &[Tab] {
        &self.tabs
    }
    pub fn active(&self) -> Option<TabId> {
        self.active
    }
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn index(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    /// Adds a live tab (not activated). `after_active` puts it right after the active tab.
    pub fn open(&mut self, url: &str, after_active: bool, now: u64) -> TabId {
        self.insert_tab(url, "", false, TabState::Live, after_active, now)
    }

    /// Adds a tab that has no page yet (session restore). It loads when activated.
    pub fn open_discarded(&mut self, url: &str, title: &str, pinned: bool, now: u64) -> TabId {
        self.open_discarded_in(url, title, pinned, None, now)
    }

    pub fn open_discarded_in(&mut self, url: &str, title: &str, pinned: bool, folder: Option<u64>, now: u64) -> TabId {
        let id = self.insert_tab_in(url, title, false, folder.filter(|_| pinned), TabState::Discarded, false, now);
        if pinned {
            self.set_pinned(id, true);
        }
        id
    }

    pub fn set_folder(&mut self, id: TabId, folder: Option<u64>) {
        if folder.is_some() {
            self.set_pinned(id, true);
        }
        if let Some(t) = self.get_mut(id) {
            t.folder = folder;
        }
    }

    /// Removes `folder_id` from all tabs (keeps them pinned in Space outside the folder).
    pub fn clear_folder(&mut self, folder_id: u64) {
        for t in &mut self.tabs {
            if t.folder == Some(folder_id) {
                t.folder = None;
            }
        }
    }

    fn insert_tab(&mut self, url: &str, title: &str, pinned: bool, state: TabState, after_active: bool, now: u64) -> TabId {
        self.insert_tab_in(url, title, pinned, None, state, after_active, now)
    }

    fn insert_tab_in(&mut self, url: &str, title: &str, pinned: bool, folder: Option<u64>, state: TabState, after_active: bool, now: u64) -> TabId {
        let id = NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed);
        let at = match (after_active, self.active.and_then(|a| self.index(a))) {
            (true, Some(i)) => i + 1,
            _ => self.tabs.len(),
        }
        .max(self.pinned_count());
        let tab = Tab {
            id,
            url: url.into(),
            title: title.into(),
            pinned,
            folder,
            state,
            audible: false,
            muted: false,
            form_dirty: false,
            downloading: false,
            hidden_since: Some(now),
        };
        self.tabs.insert(at, tab);
        id
    }

    /// Removes a tab. Returns the active tab afterwards (right neighbour, else left).
    pub fn close(&mut self, id: TabId, _now: u64) -> Option<TabId> {
        let Some(i) = self.index(id) else { return self.active };
        let tab = self.tabs.remove(i);
        self.closed.push((i, tab));
        if self.closed.len() > MAX_CLOSED {
            self.closed.remove(0);
        }
        if self.active == Some(id) {
            self.active = self.tabs.get(i).or_else(|| i.checked_sub(1).and_then(|j| self.tabs.get(j))).map(|t| t.id);
            if let Some(a) = self.active {
                if let Some(t) = self.get_mut(a) {
                    t.hidden_since = None;
                }
            }
        }
        self.active
    }

    /// Shows a tab. Returns what the app must do to its page.
    pub fn activate(&mut self, id: TabId, now: u64) -> Vec<Action> {
        if self.index(id).is_none() {
            return vec![];
        }
        if let Some(prev) = self.active.filter(|&p| p != id && !self.shown.contains(&p)) {
            if let Some(t) = self.get_mut(prev) {
                t.hidden_since = Some(now);
            }
        }
        self.active = Some(id);
        let Some(t) = self.get_mut(id) else { return vec![] };
        t.hidden_since = None;
        let act = match t.state {
            TabState::Live => return vec![],
            TabState::Frozen => Action::Thaw(id),
            TabState::Discarded => Action::Restore(id),
        };
        t.state = TabState::Live;
        vec![act]
    }

    /// Sets every tab on screen (split panes, floating windows; the active tab may be in it).
    /// Tabs that leave the set start their idle clock; sleeping tabs that join it wake up.
    pub fn set_shown(&mut self, ids: &[TabId], now: u64) -> Vec<Action> {
        let active = self.active;
        let old = std::mem::replace(&mut self.shown, ids.to_vec());
        let mut out = vec![];
        for t in &mut self.tabs {
            let on = Some(t.id) == active || self.shown.contains(&t.id);
            if !on {
                if old.contains(&t.id) {
                    t.hidden_since = Some(now);
                }
                continue;
            }
            t.hidden_since = None;
            match t.state {
                TabState::Live => {}
                TabState::Frozen => out.push(Action::Thaw(t.id)),
                TabState::Discarded => out.push(Action::Restore(t.id)),
            }
            t.state = TabState::Live;
        }
        out
    }

    /// Sets the tabs that must not sleep though hidden. One that leaves the set starts its
    /// idle clock over.
    pub fn set_kept(&mut self, ids: &[TabId], now: u64) {
        let old = std::mem::replace(&mut self.kept, ids.to_vec());
        for id in old {
            if !self.kept.contains(&id) && !self.on_screen(id) {
                if let Some(t) = self.get_mut(id) {
                    t.hidden_since = Some(now);
                }
            }
        }
    }

    fn on_screen(&self, id: TabId) -> bool {
        self.active == Some(id) || self.shown.contains(&id)
    }

    pub fn move_to(&mut self, id: TabId, index: usize) {
        let Some(i) = self.index(id) else { return };
        let tab = self.tabs.remove(i);
        let pinned = self.pinned_count();
        let at = if tab.pinned { index.min(pinned) } else { index.clamp(pinned, self.tabs.len()) };
        self.tabs.insert(at, tab);
    }

    /// Moves `ids` together (in that order) into a section (`pinned`: the Space) so they start
    /// display row `row` of it. Rows join tabs of one group (`key`), as in the side list.
    pub fn place_block(&mut self, ids: &[TabId], row: usize, pinned: bool, key: &dyn Fn(TabId) -> Option<u64>) {
        let mut block = vec![];
        for id in ids {
            if let Some(i) = self.index(*id) {
                let mut t = self.tabs.remove(i);
                t.pinned = pinned;
                block.push(t);
            }
        }
        let np = self.pinned_count();
        let (start, end) = if pinned { (0, np) } else { (np, self.tabs.len()) };
        let section: Vec<TabId> = self.tabs[start..end].iter().map(|t| t.id).collect();
        let rows = crate::split::rows(&section, key);
        let at = match rows.get(row) {
            // before the row's first tab in the list
            Some(r) => r.iter().filter_map(|id| self.index(*id)).min().unwrap_or(end),
            None => end,
        };
        for (k, t) in block.into_iter().enumerate() {
            self.tabs.insert(at + k, t);
        }
    }

    /// Pinned tabs (the saved "Space" above the divider) live at the front.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) {
        let Some(i) = self.index(id) else { return };
        if self.tabs[i].pinned == pinned {
            return;
        }
        let mut tab = self.tabs.remove(i);
        tab.pinned = pinned;
        let at = self.pinned_count();
        self.tabs.insert(at, tab);
    }

    /// Puts a tab in a section (`pinned`: the Space above the divider) at `index` within it.
    pub fn place(&mut self, id: TabId, index: usize, pinned: bool) {
        let Some(i) = self.index(id) else { return };
        let mut tab = self.tabs.remove(i);
        tab.pinned = pinned;
        let np = self.pinned_count();
        let at = if pinned { index.min(np) } else { (np + index).min(self.tabs.len()) };
        self.tabs.insert(at, tab);
    }

    /// Puts a saved tab to sleep: its page goes, the tab stays. Returns the page action, if
    /// the tab still had a page. The caller picks another active tab ([`Tabs::fallback`]).
    pub fn unload(&mut self, id: TabId, now: u64) -> Option<Action> {
        let t = self.get_mut(id)?;
        if t.hidden_since.is_none() {
            t.hidden_since = Some(now);
        }
        if t.state == TabState::Discarded {
            return None;
        }
        t.state = TabState::Discarded;
        Some(Action::Discard(id))
    }

    /// Where to go when the active saved tab is put to sleep: the top one-time tab.
    pub fn fallback(&self, except: TabId) -> Option<TabId> {
        self.tabs.iter().find(|t| !t.pinned && t.id != except).map(|t| t.id)
    }

    /// Closes every one-time tab (below the divider). They can be reopened like closed tabs.
    /// Returns the closed ids; if the active tab was one of them there is no active tab.
    pub fn clear_temporary(&mut self) -> Vec<TabId> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.tabs.len() {
            if self.tabs[i].pinned {
                i += 1;
                continue;
            }
            let tab = self.tabs.remove(i);
            out.push(tab.id);
            self.closed.push((i, tab));
        }
        while self.closed.len() > MAX_CLOSED {
            self.closed.remove(0);
        }
        if self.active.is_some_and(|a| out.contains(&a)) {
            self.active = None;
        }
        out
    }

    pub fn set_audible(&mut self, id: TabId, audible: bool, now: u64) {
        self.set_protect(id, now, |t| &mut t.audible, audible);
    }

    pub fn set_form_dirty(&mut self, id: TabId, dirty: bool, now: u64) {
        self.set_protect(id, now, |t| &mut t.form_dirty, dirty);
    }

    pub fn set_downloading(&mut self, id: TabId, on: bool, now: u64) {
        self.set_protect(id, now, |t| &mut t.downloading, on);
    }

    /// When a protection ends on a hidden tab, its idle clock starts over.
    fn set_protect(&mut self, id: TabId, now: u64, field: fn(&mut Tab) -> &mut bool, on: bool) {
        let seen = self.on_screen(id);
        let Some(t) = self.get_mut(id) else { return };
        let was = std::mem::replace(field(t), on);
        if was && !on && !seen {
            t.hidden_since = Some(now);
        }
    }

    /// Brings back the last closed tab at its old place and makes it active.
    /// Its page is not loaded yet: call `activate` to get [`Action::Restore`].
    pub fn reopen_closed(&mut self, now: u64) -> Option<TabId> {
        let (i, old) = self.closed.pop()?;
        let id = self.insert_tab(&old.url, &old.title, false, TabState::Discarded, false, now);
        let at = i.clamp(self.pinned_count(), self.tabs.len() - 1);
        self.move_to(id, at);
        if old.pinned {
            self.set_pinned(id, true);
        }
        if let Some(prev) = self.active {
            if let Some(t) = self.get_mut(prev) {
                t.hidden_since = Some(now);
            }
        }
        self.active = Some(id);
        Some(id)
    }

    /// How long a tab has been out of use. None: on screen, or it must stay awake.
    fn idle(&self, t: &Tab, now: u64) -> Option<u64> {
        if self.on_screen(t.id) || self.kept.contains(&t.id) || t.audible || t.form_dirty || t.downloading {
            return None;
        }
        t.hidden_since.map(|since| now.saturating_sub(since))
    }

    /// Over the memory limit: the tab with a page that was unseen longest (at least `min` s), to
    /// [`Tabs::unload`], and for how long.
    pub fn idle_longest(&self, now: u64, min: u64) -> Option<(u64, TabId)> {
        self.tabs
            .iter()
            .filter(|t| t.state != TabState::Discarded)
            .filter_map(|t| Some((self.idle(t, now)?, t.id)))
            .filter(|&(idle, _)| idle >= min)
            .max_by_key(|&(idle, id)| (idle, std::cmp::Reverse(id)))
    }

    pub fn tick(&mut self, now: u64, p: &Policy) -> Vec<Action> {
        let idle: Vec<_> = self.tabs.iter().map(|t| self.idle(t, now)).collect();
        let mut out = Vec::new();
        for (t, idle) in self.tabs.iter_mut().zip(idle) {
            let Some(idle) = idle else { continue };
            if t.state != TabState::Discarded && idle >= p.discard_after_s {
                t.state = TabState::Discarded;
                out.push(Action::Discard(t.id));
            } else if t.state == TabState::Live && idle >= p.freeze_after_s {
                t.state = TabState::Frozen;
                out.push(Action::Freeze(t.id));
            }
        }
        out
    }
}
