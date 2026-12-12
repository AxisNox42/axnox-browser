//! Putting the state on screen: pages, tab list, address, efficiency mode.
use super::*;

impl Browser {
    /// Shows the active tab (with its split group), hides what left the screen, and
    /// updates the chrome.
    pub(super) fn show_active(&mut self) {
        let want: Vec<TabId> = match self.tabs.active() {
            Some(a) => panes::place(&self.board, a, Rect::default()).into_iter().map(|(t, _)| t).collect(),
            None => vec![],
        };
        if want != self.shown {
            let gone: Vec<TabId> = self.shown.iter().copied().filter(|t| !want.contains(t)).collect();
            for t in gone {
                if let Some(p) = self.pages.get(&t) {
                    p.show(false);
                }
                self.trim(t);
            }
            self.shown = want;
            let now = self.now();
            let visible = self.board.visible(self.tabs.active());
            for a in self.tabs.set_shown(&visible, now) {
                self.act(a);
            }
            self.layout();
            for t in self.shown.clone() {
                self.reveal(t);
            }
        } else {
            self.refresh_panes();
            if let Some(a) = self.tabs.active() {
                self.reveal(a);
            }
        }
        self.refresh_chrome();
        self.refresh_eco();
        self.ext_reload_stale();
    }

    /// Shows the page of `id` if it is the visible tab and has painted something.
    pub(super) fn reveal(&self, id: TabId) {
        if !self.shown.contains(&id) || self.unpainted.contains(&id) || self.minimized {
            return;
        }
        if let Some(p) = self.pages.get(&id) {
            lean::untrim(p);
            p.show(true);
            if !self.address_focused && self.tabs.active() == Some(id) {
                p.focus();
            }
        }
    }

    /// Low memory mode for a page out of sight, unless it is playing sound.
    pub(super) fn trim(&self, id: TabId) {
        if self.tabs.get(id).is_some_and(|t| t.audible) {
            return;
        }
        if let Some(p) = self.pages.get(&id) {
            lean::trim(p);
        }
    }

    /// Minimized: the visible page stops drawing too (sound keeps playing).
    pub(super) fn set_minimized(&mut self, on: bool) {
        if self.minimized == on {
            return;
        }
        self.minimized = on;
        for id in self.shown.clone() {
            if on {
                if let Some(p) = self.pages.get(&id) {
                    p.show(false);
                }
                self.trim(id);
            } else {
                self.reveal(id);
            }
        }
        self.refresh_eco();
    }

    /// Efficiency mode for every renderer that isn't drawing the visible tab.
    pub(super) fn draw_eco(&self) {
        if let Some(env) = self.engine.env() {
            // minimized: only a tab playing sound keeps full speed
            let visible: Vec<_> = self
                .board
                .visible(self.tabs.active())
                .into_iter()
                .filter(|&t| !self.minimized || self.tabs.get(t).is_some_and(|x| x.audible) || self.board.float_of(t).is_some_and(|f| f.pip))
                .filter_map(|t| self.pages.get(&t))
                .chain(self.ext_popup_page())
                .map(Page::webview)
                .collect();
            crate::eco::refresh(env, &visible);
        }
    }

    /// A site's icon (tabs, search suggestions): memory cache, then `<data>/favicons/<host>.png`.
    pub(super) fn icon_for(&self, url: &str) -> Option<slint::Image> {
        // the browser's own pages (new tab, settings) wear the app icon
        if pages::is_internal(url) {
            return chrome::app_icon();
        }
        let key = chrome::icon_key(url);
        if !chrome::icon_file_ok(&key) {
            return None;
        }
        let dir = self.data.join(files::FAVICONS);
        self.icons
            .borrow_mut()
            .entry(key)
            .or_insert_with_key(|k| std::fs::read(dir.join(format!("{k}.png"))).ok().and_then(|b| chrome::decode_icon(&b)))
            .clone()
    }

    pub(super) fn draw_tabs(&self) {
        let Some(ui) = self.ui() else { return };
        let meta = &self.meta;
        let board = &self.board;
        let order: Vec<TabId> = self.tabs.list().iter().map(|t| t.id).collect();
        let side = !self.settings.tabs_top();
        let groups = self.display_rows(&order, side);
        let pinned_rows = groups.iter().filter(|r| self.tabs.get(r[0]).is_some_and(|t| t.pinned)).count();
        let rows = chrome::tab_rows(
            self.tabs.list(),
            &groups,
            &|row| board.group_of(row[0]).filter(|_| row.len() > 1).map_or(row[0], |g| g.focus),
            &|id| meta.get(&id).is_some_and(|m| m.loading),
            &|url| self.icon_for(url),
            &|id| board.group_of(id).is_some(),
            &|id| board.float_of(id).is_some(),
        );
        let br = ui.global::<Bridge>();
        if let Some(fresh) = chrome::set_rows(br.get_tabs(), rows) {
            br.set_tabs(fresh);
        }
        br.set_pinned_count(pinned_rows as i32);
        let active = self.tabs.active().map_or(-1, |a| a as i32);
        br.set_active_id(active);
        br.set_active_row(groups.iter().position(|r| r.iter().any(|&id| id as i32 == active)).map_or(-1, |i| i as i32));
    }

    /// Rows of the tab list: in the side list a split group is one row; the top strip shows
    /// every tab.
    pub(super) fn display_rows(&self, order: &[TabId], side: bool) -> Vec<Vec<TabId>> {
        if side {
            lepton::split::rows(order, &|t| self.board.group_of(t).map(|g| g.id))
        } else {
            order.iter().map(|&t| vec![t]).collect()
        }
    }

    pub(super) fn draw_chrome(&self) {
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        let tab = self.tabs.active().and_then(|a| self.tabs.get(a));
        let m = self.tabs.active().and_then(|a| self.meta.get(&a)).copied().unwrap_or_default();
        br.set_loading(m.loading);
        br.set_can_back(m.back);
        br.set_can_forward(m.forward);
        // the address box only shows the page's address (typing happens in the center bar)
        br.set_address(tab.map(|t| address_text(&t.url)).unwrap_or_default().into());
        let title = tab.map(|t| t.title.as_str()).filter(|t| !t.is_empty());
        ui.set_win_title(
            match title {
                Some(t) => format!("{t} — {APP_NAME}"),
                None => APP_NAME.into(),
            }
            .into(),
        );
    }

    /// The page area in physical pixels.
    pub(super) fn content_px(&self) -> Option<(i32, i32, i32, i32, f32)> {
        let ui = self.ui()?;
        let s = ui.window().scale_factor();
        let x = (ui.get_cx() * s).round() as i32;
        let y = (ui.get_cy() * s).round() as i32;
        let r = ((ui.get_cx() + ui.get_cw()) * s).round() as i32;
        let b = ((ui.get_cy() + ui.get_ch()) * s).round() as i32;
        Some((x, y, r - x, b - y, s))
    }

    /// The page area in logical px, at (0, 0).
    pub(super) fn area(&self) -> Rect {
        self.ui().map_or(Rect::default(), |ui| Rect { x: 0., y: 0., w: ui.get_cw(), h: ui.get_ch() })
    }

    pub(super) fn layout(&mut self) {
        let Some((x, y, _, _, s)) = self.content_px() else { return };
        let Some(ui) = self.ui() else { return };
        let (cx, cy) = (ui.get_cx(), ui.get_cy());
        let holes: Vec<[f32; 4]> = self.holes.values().map(|[hx, hy, hw, hh]| [hx - cx, hy - cy, *hw, *hh]).collect();
        let radius = (ui.get_card_radius() * s).round() as i32;
        let Some(active) = self.tabs.active() else { return };
        for (id, r) in panes::place(&self.board, active, self.area()) {
            let Some(p) = self.pages.get_mut(&id) else { continue };
            // round edges, not sizes, so neighbouring panes keep the same gap
            let l = x + (r.x * s).round() as i32;
            let t = y + (r.y * s).round() as i32;
            let w = x + ((r.x + r.w) * s).round() as i32 - l;
            let h = y + ((r.y + r.h) * s).round() as i32 - t;
            p.set_bounds(l, t, w, h, radius);
            let px = |v: f32| (v * s).round() as i32;
            p.set_holes(panes::holes_for(r, &holes).into_iter().map(|[a, b, c, d]| [px(a), px(b), px(c), px(d)]).collect());
        }
        self.refresh_panes();
        self.place_floats();
        self.ext_place();
    }

    pub(super) fn close_overlays(&self) {
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_menu_open(false);
            ov.set_about_open(false);
            ov.set_tab_menu_id(-1);
            // a panel that just opened by itself stays (the page takes focus right after)
            if self.dl_opened.elapsed() > tuning::PANEL_GRACE {
                ov.set_dl_open(false);
            }
            if !self.ext_just_opened() {
                ov.set_ext_open(false);
                ov.set_ext_popup_open(false);
            }
        }
    }

    /// F11: the page fills the screen with the bars hidden; F11 again comes back.
    pub(super) fn toggle_fullscreen(&mut self) {
        if let Some(ui) = self.ui() {
            let on = !ui.window().is_fullscreen();
            self.close_overlays();
            ui.set_fullscreen(on);
            ui.window().set_fullscreen(on);
        }
    }

    /// The page area in window coordinates (logical px).
    pub(super) fn page_rect(&self) -> Rect {
        self.ui().map_or(Rect::default(), |ui| Rect { x: ui.get_cx(), y: ui.get_cy(), w: ui.get_cw(), h: ui.get_ch() })
    }

    /// These three only ask: the drawing happens once, when everything that came in has been
    /// handled ([`Browser::flush`]).
    pub(super) fn refresh_tabs(&self) {
        self.mark(|s| s.tabs = true);
    }

    pub(super) fn refresh_chrome(&self) {
        self.mark(|s| s.chrome = true);
    }

    pub(super) fn refresh_eco(&self) {
        self.mark(|s| s.eco = true);
    }
}
