//! Split view: panes, dividers, dropping a tab on the page.
use super::*;

impl Browser {
    /// Takes a tab out of its split group (closed, asleep). Returns the pane that takes over
    /// the group's focus, if the group is still on screen.
    /// `shown` keeps the tab until [`Self::show_active`] sees the change and lays out again.
    pub(super) fn leave_group(&mut self, id: TabId) -> Option<TabId> {
        if self.board.float_of(id).is_some() {
            self.close_float(id);
            return None;
        }
        let focus = self.board.group_of(id).map(|g| g.focus);
        let g = self.board.remove(id);
        let next = match g {
            Some(g) => self.board.groups().iter().find(|x| x.id == g).map(|x| x.focus),
            None => {
                // the group dissolved: the other pane is the one left on screen
                self.shown.iter().copied().find(|&t| t != id)
            }
        };
        focus.and(next)
    }

    pub(super) fn mode(&self) -> SplitMode {
        SplitMode::from_key(&self.settings.split_mode)
    }

    /// The pane under (x, y) page-area px and where a tab dropped there would go.
    pub(super) fn drop_target(&self, x: f32, y: f32) -> Option<(TabId, Rect, Option<Side>)> {
        let a = self.tabs.active()?;
        let (t, r) = panes::place(&self.board, a, self.area()).into_iter().find(|(_, r)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)?;
        Some((t, r, lepton::split::drop_zone(r, x, y)))
    }

    /// While a tab is dragged: over the page, a guide shows where it would go.
    pub(super) fn drag_over(&mut self, d: TabDrag) {
        let page = self.page_rect();
        let target = d.list.over_page(page, d.x, d.y).then(|| self.drop_target(d.x - page.x, d.y - page.y)).flatten().filter(|(t, _, _)| *t != d.id);
        let (Some((_, r, zone)), Some(ui), Some((px, py, _, _, s))) = (target, self.ui(), self.content_px()) else {
            crate::dropguide::hide();
            return;
        };
        let Some(hwnd) = platform::main_hwnd(ui.window()) else { return };
        let g = lepton::split::zone_rect(r, zone);
        let p = |v: f32| (v * s).round() as i32;
        crate::dropguide::show(hwnd, px + p(g.x), py + p(g.y), p(g.w), p(g.h));
    }

    /// A tab dropped on the page: an edge splits that pane, the middle shows it there.
    pub(super) fn drop_on_page(&mut self, id: TabId, x: f32, y: f32) {
        let Some((target, _, zone)) = self.drop_target(x, y) else { return };
        if target == id {
            return;
        }
        if self.mode() != SplitMode::Float && self.board.float_of(id).is_some() {
            self.close_float(id);
        }
        if self.mode() == SplitMode::Float {
            // free mode: the tab floats where it was dropped
            let d = crate::float::default_rect(self.area());
            let r = Rect { x: x - d.w / 2.0, y: y - 14.0, ..d };
            let r = clamp_inside(r, self.area());
            self.float_tab(id, Some(r), false);
            return;
        }
        match zone {
            Some(side) => {
                let mode = match self.mode() {
                    SplitMode::Float => SplitMode::Tile,
                    m => m,
                };
                match self.board.split(target, id, side, mode) {
                    Ok(_) => self.activate(id),
                    Err(SplitErr::Full) => {
                        self.notice(FULL_NOTICE);
                    }
                    Err(_) => {}
                }
            }
            None => {
                // the middle: this tab takes that pane's place (or simply shows)
                self.board.replace(target, id);
                self.activate(id);
            }
        }
        self.changed();
    }

    /// The pane outlines and dividers the chrome draws in the gaps between pages.
    pub(super) fn refresh_panes(&mut self) {
        let Some(ui) = self.ui() else { return };
        let area = self.area();
        let (boxes, divs) = match self.tabs.active() {
            Some(a) if self.board.group_of(a).is_some() => (
                panes::place(&self.board, a, area)
                    .into_iter()
                    .map(|(t, r)| crate::PaneBox { x: r.x, y: r.y, w: r.w, h: r.h, focused: t == a })
                    .collect(),
                panes::lines(&self.board, a, area),
            ),
            _ => (vec![], vec![]),
        };
        let rows: Vec<crate::DividerBox> = divs
            .iter()
            .map(|d| crate::DividerBox { x: d.rect.x, y: d.rect.y, w: d.rect.w, h: d.rect.h, row: d.dir == lepton::split::Dir::Row })
            .collect();
        let moved = self.divs.first().map(|d| d.rect) != divs.first().map(|d| d.rect);
        self.divs = divs;
        self.sync_dual();
        let br = ui.global::<Bridge>();
        let pair = self.tabs.active().and_then(|a| self.board.group_of(a)).filter(|g| chrome::DUAL && self.board.pair(g.id).is_some());
        br.set_dual_ready(pair.is_some());
        br.set_dual_linked(pair.is_some_and(|g| g.linked));
        // where the divider's buttons come out, for the smoke test (window px)
        if let (Some(d), true, true) = (self.divs.first(), moved, pair.is_some()) {
            let s = ui.window().scale_factor();
            let at = |v: f32| (v * s).round();
            crate::log::line(&format!("dual at {},{},{}", at(ui.get_cx() + d.rect.x + d.rect.w / 2.), at(ui.get_cy() + d.rect.y + d.rect.h / 2.), at(28.)));
        }
        if let Some(m) = chrome::set_rows(br.get_panes(), boxes) {
            br.set_panes(m);
        }
        if let Some(m) = chrome::set_rows(br.get_dividers(), rows) {
            br.set_dividers(m);
        }
    }

    /// A divider was dragged: `pos` is where it starts now (page-area coordinates).
    pub(super) fn drag_divider(&mut self, i: usize, pos: f32, done: bool) {
        let (Some(d), Some(a)) = (self.divs.get(i).cloned(), self.tabs.active()) else { return };
        let Some(g) = self.board.group_of(a).map(|g| g.id) else { return };
        let area = self.area();
        self.board.set_ratio(g, &d.path, pos, area, lepton::split::GAP);
        self.layout();
        if done {
            self.changed();
        }
    }

    /// Shows `other` next to the active tab.
    pub(super) fn split_with(&mut self, other: TabId, side: Side) {
        let Some(a) = self.tabs.active() else { return };
        if other == a {
            return self.split_new(side);
        }
        let mode = self.mode();
        if mode == SplitMode::Float {
            return self.float_tab(other, None, false);
        }
        if self.board.float_of(other).is_some() {
            // a floating tab comes back into the main window to be a pane
            self.close_float(other);
        }
        match self.board.split(a, other, side, mode) {
            Ok(_) => {
                self.activate(other);
            }
            Err(SplitErr::Full) => {
                self.notice(FULL_NOTICE);
            }
            Err(_) => {}
        }
    }

    /// A new pane with a new-tab page and the search bar (typing loads it in that pane).
    pub(super) fn split_new(&mut self, side: Side) {
        let Some(a) = self.tabs.active() else { return };
        let mode = match self.mode() {
            SplitMode::Float => SplitMode::Tile,
            m => m,
        };
        if self.board.group_of(a).is_some_and(|g| self.board.members(g.id).len() >= mode.max_panes()) {
            self.notice(FULL_NOTICE);
            return;
        }
        let id = self.open_tab(pages::NEWTAB, true, false);
        self.split_with(id, side);
        self.open_command(false);
    }

    pub(super) fn ungroup(&mut self) {
        let Some(a) = self.tabs.active() else { return };
        if let Some(g) = self.board.group_of(a).map(|g| g.id) {
            self.board.ungroup(g);
            self.show_active();
            self.changed();
        }
    }
}
