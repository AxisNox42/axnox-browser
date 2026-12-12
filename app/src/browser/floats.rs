//! Floating windows and picture-in-picture.
use super::*;

impl Browser {
    /// A tab the main window can show instead of `except` (not floating).
    pub(super) fn next_main(&self, except: TabId) -> Option<TabId> {
        let ok = |t: TabId| t != except && self.board.float_of(t).is_none();
        self.tabs.fallback(except).filter(|&t| ok(t)).or_else(|| self.tabs.list().iter().map(|t| t.id).find(|&t| ok(t)))
    }

    /// Tells the tab list which tabs are on screen (main window and floating windows).
    pub(super) fn sync_shown(&mut self) {
        let now = self.now();
        let visible = self.board.visible(self.tabs.active());
        for a in self.tabs.set_shown(&visible, now) {
            self.act(a);
        }
    }

    /// The page area's top-left on screen (physical px) and the main window's scale.
    pub(super) fn page_origin(&self) -> Option<(i32, i32, f32)> {
        let ui = self.ui()?;
        let (ox, oy) = platform::client_origin(ui.window())?;
        let (x, y, _, _, s) = self.content_px()?;
        Some((ox + x, oy + y, s))
    }

    /// Puts tab `id` in a window of its own. `rect`: page-area logical px (picture-in-picture:
    /// screen logical px); None = the default place.
    pub fn float_tab(&mut self, id: TabId, rect: Option<Rect>, pip: bool) {
        if self.tabs.get(id).is_none() {
            return;
        }
        if let Some(w) = self.floats.get(&id) {
            w.front();
            return;
        }
        let rect = match rect {
            Some(r) => r,
            None if pip => self.ui().and_then(|ui| platform::main_hwnd(ui.window())).map_or(
                Rect { x: 0., y: 0., w: tuning::PIP_SIZE.0, h: tuning::PIP_SIZE.1 },
                |h| crate::float::pip_default_rect(crate::float::work_area(h, self.page_origin().map_or(1.0, |o| o.2))),
            ),
            None => crate::float::default_rect(self.area()),
        };
        let title = self.tabs.get(id).map(|t| t.title.clone()).unwrap_or_default();
        let w = match FloatWin::open(id, &title, pip) {
            Ok(w) => w,
            Err(e) => {
                self.notice(e);
                return;
            }
        };
        let was_active = self.tabs.active() == Some(id);
        let pane = self.leave_group(id);
        self.board.float(id, rect, pip);
        self.floats.insert(id, w);
        self.place_float(id);
        if let Some(w) = self.floats.get(&id) {
            let _ = w.ui.show();
            w.when_ready(id);
        }
        if was_active {
            match pane.or_else(|| self.next_main(id)) {
                Some(n) => self.activate(n),
                None => self.blank_tab(),
            }
        } else {
            self.show_active();
        }
        self.sync_shown();
        self.refresh_tabs();
        self.changed();
    }

    /// Back into the main window (as the active tab).
    pub fn unfloat_tab(&mut self, id: TabId) {
        self.close_command();
        self.close_float(id);
        self.activate(id);
        self.sync_shown();
        self.changed();
    }

    /// Closes the floating window of `id`; its page goes back into the main window (hidden).
    pub(super) fn close_float(&mut self, id: TabId) {
        if self.board.unfloat(id).is_some_and(|f| f.pip) {
            if let Some(p) = self.pages.get(&id) {
                p.eval("window.__axnoxPip && window.__axnoxPip.off()");
            }
        }
        let Some(w) = self.floats.remove(&id) else { return };
        if let Some(main) = self.ui().and_then(|ui| platform::main_hwnd(ui.window())) {
            for p in [self.pages.get_mut(&id), self.parked.get_mut(&id)].into_iter().flatten() {
                p.show(false);
                p.set_own_menu(true);
                if let Err(e) = p.reparent(main.0 as isize) {
                    crate::log::line(&e);
                }
            }
        }
        let _ = w.ui.hide();
        self.refresh_tabs();
    }

    /// Picture-in-picture: the page's video in a small window over every other app. Looks
    /// for the video first (the page answers with `pip:found` or `pip:none`).
    pub fn pip_tab(&mut self, id: TabId) {
        if self.board.float_of(id).is_some_and(|f| f.pip) {
            if let Some(w) = self.floats.get(&id) {
                w.front();
            }
            return;
        }
        match self.pages.get(&id) {
            // one request at a time (a page that never answers can be asked again later)
            Some(p) if self.pip_pending.get(&id).is_none_or(|t| t.elapsed() > tuning::PIP_RETRY) => {
                self.pip_pending.insert(id, Instant::now());
                p.eval(&format!("{}
window.__axnoxPip.on();", crate::webview::PIP_JS));
            }
            Some(_) => {}
            None => {
                self.notice(NO_VIDEO_NOTICE);
            }
        }
    }

    pub(super) fn pip_event(&mut self, id: TabId, cmd: PipMsg) {
        // only answers to our own request, and the bar of a PIP window that exists
        let ok = match cmd {
            PipMsg::Found | PipMsg::None => self.pip_pending.remove(&id).is_some_and(|t| t.elapsed() < tuning::PIP_ANSWER),
            _ => self.board.float_of(id).is_some_and(|f| f.pip),
        };
        if !ok {
            return;
        }
        match cmd {
            PipMsg::Found => {
                if self.board.float_of(id).is_some_and(|f| !f.pip) {
                    // a floating window becomes picture-in-picture
                    self.close_float(id);
                }
                self.float_tab(id, None, true);
            }
            PipMsg::None => {
                self.notice(NO_VIDEO_NOTICE);
            }
            PipMsg::Back => self.unfloat_tab(id),
            PipMsg::Close => {
                // X: stop watching; the tab stays in the list where it was
                if let Some(p) = self.pages.get(&id) {
                    p.eval("window.__axnoxPip && window.__axnoxPip.off(true)");
                }
                self.close_float(id);
                self.show_active();
                self.sync_shown();
                self.changed();
            }
            PipMsg::Drag => {
                if let Some(w) = self.floats.get(&id) {
                    w.start_drag(None);
                }
            }
        }
    }

    /// The floating window exists: page in, window owned (or top-most).
    pub(super) fn float_ready(&mut self, id: TabId) {
        let Some(main) = self.ui().and_then(|ui| platform::main_hwnd(ui.window())) else { return };
        let Some(w) = self.floats.get(&id) else { return };
        w.attach(main);
        self.place_float(id);
        self.attach_page(id);
    }

    /// Moves the page of `id` into its floating window and fits it under the header.
    pub(super) fn attach_page(&mut self, id: TabId) {
        let Some(w) = self.floats.get(&id) else { return };
        let (Some(h), Some((x, y, pw, ph))) = (w.hwnd(), w.page_px()) else { return };
        let Some(p) = self.pages.get_mut(&id) else { return };
        if let Err(e) = p.reparent(h.0 as isize) {
            crate::log::line(&e);
            return;
        }
        p.set_holes(vec![]);
        // a floating window draws no menus: the engine's own right-click menu there
        p.set_own_menu(false);
        p.set_bounds(x, y, pw, ph, 0);
        lean::untrim(p);
        p.show(true);
    }

    /// Puts the window of `id` where the board says.
    pub(super) fn place_float(&self, id: TabId) {
        let (Some(f), Some(w), Some((ox, oy, s))) = (self.board.float_of(id), self.floats.get(&id), self.page_origin()) else {
            return;
        };
        let r = f.rect;
        let p = |v: f32| (v * s).round() as i32;
        let (x, y) = if f.pip { (p(r.x), p(r.y)) } else { (ox + p(r.x), oy + p(r.y)) };
        w.set_rect_px(x, y, p(r.w), p(r.h));
    }

    /// The main window moved or changed size: floating windows keep their place in it
    /// (kept inside the page area when the setting says so).
    pub(super) fn place_floats(&mut self) {
        let area = self.area();
        let confine = self.settings.float_confine;
        let ids: Vec<TabId> = self.board.floats().iter().filter(|f| !f.pip).map(|f| f.tab).collect();
        for id in ids {
            if confine && area.w > 0.0 {
                if let Some(f) = self.board.float_mut(id) {
                    f.rect = fit_float(f.rect, area, tuning::FLOAT_MIN.0, tuning::FLOAT_MIN.1);
                }
            }
            self.place_float(id);
        }
    }

    /// A command from a floating window.
    pub(super) fn float_cmd(&mut self, id: TabId, cmd: FloatCmd) {
        match cmd {
            FloatCmd::Ready => self.float_ready(id),
            FloatCmd::Move => {
                self.board.raise(id);
                if let Some(w) = self.floats.get(&id) {
                    w.start_drag(None);
                }
            }
            FloatCmd::Dock => self.unfloat_tab(id),
            FloatCmd::Close => self.close_tab(id),
            FloatCmd::Raise => self.board.raise(id),
            FloatCmd::Moved => self.float_moved(id),
            FloatCmd::Resize(edge) => {
                if let Some(w) = self.floats.get(&id) {
                    w.start_drag(Some(edge));
                }
            }
        }
    }

    /// The user moved or sized a floating window: remember where, refit the page.
    pub(super) fn float_moved(&mut self, id: TabId) {
        let Some(w) = self.floats.get(&id) else { return };
        if let (Some((x, y, pw, ph)), Some(p)) = (w.page_px(), self.pages.get_mut(&id)) {
            p.set_bounds(x, y, pw, ph, 0);
        }
        let (Some((sx, sy, sw, sh)), Some((ox, oy, s))) = (w.rect_px(), self.page_origin()) else { return };
        let Some(pip) = self.board.float_of(id).map(|f| f.pip) else { return };
        let l = |v: i32| v as f32 / s;
        let r = if pip { Rect { x: l(sx), y: l(sy), w: l(sw), h: l(sh) } } else { Rect { x: l(sx - ox), y: l(sy - oy), w: l(sw), h: l(sh) } };
        let area = self.area();
        let fit = if !pip && self.settings.float_confine && area.w > 0.0 {
            fit_float(r, area, tuning::FLOAT_MIN.0, tuning::FLOAT_MIN.1)
        } else {
            r
        };
        let Some(f) = self.board.float_mut(id) else { return };
        let old = f.rect;
        f.rect = fit;
        if (fit.x - r.x).abs() > 1.0 || (fit.y - r.y).abs() > 1.0 || (fit.w - r.w).abs() > 1.0 || (fit.h - r.h).abs() > 1.0 {
            self.place_float(id);
        }
        if (old.x - fit.x).abs() > 1.0 || (old.y - fit.y).abs() > 1.0 || (old.w - fit.w).abs() > 1.0 || (old.h - fit.h).abs() > 1.0 {
            self.changed();
        }
    }
}
