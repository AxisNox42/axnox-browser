//! Settings taking effect.
use super::*;
use lepton::store::{LAYOUT_SIDE, LAYOUT_TOP};

impl Browser {
    /// Puts the layout for the current settings (and pack) on the window.
    pub(super) fn apply_layout(&mut self) {
        let Some(ui) = self.ui() else { return };
        let l = window_layout(self.pack_layout.as_ref(), &self.settings);
        chrome::apply_layout(&ui, &l, self.settings.compact, self.settings.tabs_top());
        self.menu_site_off.set(chrome::NO_SITE);
        self.prune_auto_holes();
    }

    pub(super) fn toggle_compact(&mut self) {
        let mut s = self.settings.clone();
        s.compact = !s.compact;
        self.apply_settings(s);
    }

    pub(super) fn toggle_tab_side(&mut self) {
        if self.pack_layout.is_some() {
            self.notice("UI 팩의 layout.json을 쓰는 중이라 탭 위치는 팩이 정합니다");
            return;
        }
        let mut s = self.settings.clone();
        s.tab_layout = if s.tabs_top() { LAYOUT_SIDE } else { LAYOUT_TOP }.into();
        self.apply_settings(s);
    }

    /// Are mouse gestures off on this address's website? None: not a website, or no gestures.
    pub(super) fn site_gestures_off(&self, url: &str) -> Option<bool> {
        #[cfg(all(windows, feature = "cef"))]
        return lepton::gesture::site(url).map(|s| crate::gesture::site_off(&s));
        #[cfg(not(all(windows, feature = "cef")))]
        {
            let _ = url;
            None
        }
    }

    /// "이 사이트에서 마우스 제스처 끄기 / 켜기" for the page of tab `id`.
    pub(super) fn toggle_site_gestures(&mut self, id: TabId) {
        let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
        let (Some(site), Some(off)) = (lepton::gesture::site(&url), self.site_gestures_off(&url)) else {
            self.notice_short("마우스 제스처는 웹사이트에서만 끄고 켤 수 있습니다");
            return;
        };
        let mut s = self.settings.clone();
        let before = s.gesture_off_sites.len();
        if off {
            s.gesture_off_sites.retain(|e| lepton::gesture::covering(std::slice::from_ref(e), &site).is_none());
        } else if !self.private {
            s.gesture_off_sites.push(site.clone());
        }
        #[cfg(all(windows, feature = "cef"))]
        if off || self.private {
            crate::gesture::set_private_off(&site, !off);
        }
        // a private window's choice is not written down
        if s.gesture_off_sites.len() != before {
            self.apply_settings(s);
        }
        self.refresh_chrome();
        self.notice_short(&match (off, self.private) {
            (true, _) => format!("{site}에서 마우스 제스처를 다시 켰습니다"),
            (false, false) => format!("{site}에서 마우스 제스처를 껐습니다"),
            (false, true) => format!("{site}에서 브라우저를 닫을 때까지 마우스 제스처를 껐습니다"),
        });
    }

    /// Is recoloring light pages dark off on this address's website? None: not a website, or the
    /// setting is not in use.
    pub(super) fn site_dark_off(&self, url: &str) -> Option<bool> {
        #[cfg(all(windows, feature = "cef"))]
        return lepton::gesture::site(url).filter(|_| crate::webview::dark::on()).map(|s| crate::webview::dark::site_off(&s));
        #[cfg(not(all(windows, feature = "cef")))]
        {
            let _ = url;
            None
        }
    }

    /// "이 사이트는 어둡게 바꾸지 않기 / 이 사이트도 어둡게 바꾸기" for the page of tab `id`.
    pub(super) fn toggle_site_dark(&mut self, id: TabId) {
        let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
        let (Some(site), Some(off)) = (lepton::gesture::site(&url), self.site_dark_off(&url)) else { return };
        let mut s = self.settings.clone();
        let before = s.dark_off_sites.len();
        if off {
            s.dark_off_sites.retain(|e| lepton::gesture::covering(std::slice::from_ref(e), &site).is_none());
        } else if !self.private {
            s.dark_off_sites.push(site.clone());
        }
        #[cfg(all(windows, feature = "cef"))]
        if off || self.private {
            crate::webview::dark::set_private_off(&site, !off);
        }
        if s.dark_off_sites.len() != before {
            self.apply_settings(s);
        }
        self.refresh_chrome();
        self.notice_short(&match (off, self.private) {
            (true, _) => format!("{site}에서도 어둡게 바꿉니다"),
            (false, false) => format!("{site}에서는 원래 색으로 보입니다"),
            (false, true) => format!("{site}에서는 브라우저를 닫을 때까지 원래 색으로 보입니다"),
        });
    }

    pub fn apply_settings(&mut self, s: Settings) {
        if s.download_dir != self.settings.download_dir {
            if let Some(p) = self.active_page() {
                dl::set_folder(&p.webview(), s.download_dir.as_deref());
            }
        }
        dl::set_ask(s.download_ask);
        #[cfg(all(windows, feature = "cef"))]
        crate::gesture::set(&s);
        #[cfg(all(windows, feature = "cef"))]
        crate::webview::dark::set(&s);
        #[cfg(target_os = "macos")]
        if s.adblock != self.settings.adblock {
            if let Some(p) = self.active_page() {
                crate::adblock::sync(&p.webview(), crate::adblock::bundled_dir().as_deref(), s.adblock);
            }
        }
        if s.animations != self.settings.animations {
            if let Some(ui) = self.ui() {
                chrome::set_animations(&ui, &self.theme, s.animations);
            }
        }
        // profile-wide: any page will do
        if let Some(p) = self.pages.values().next() {
            if s.page_theme != self.settings.page_theme {
                crate::webview::profile::set_color_scheme(&p.webview(), &s.page_theme);
            }
            if s.tracking != self.settings.tracking {
                crate::webview::profile::set_tracking(&p.webview(), &s.tracking);
                #[cfg(feature = "cef")]
                if (s.tracking == "strict") != crate::webview::third_party_blocked() {
                    self.notice("추적 방지 바꾼 내용은 Lutra를 다시 시작하면 적용됩니다");
                }
            }
        }
        if s.zoom != self.settings.zoom {
            for p in self.pages.values() {
                p.set_zoom(s.zoom);
            }
        }
        if crate::app_icon::select(&s.app_icon) {
            let img = crate::app_icon::image();
            if let Some(ui) = self.ui() {
                ui.global::<Bridge>().set_app_icon(img.clone());
            }
            for w in self.floats.values() {
                w.ui.set_app_icon(img.clone());
            }
            crate::app_icon::apply_to_shell(crate::app_icon::current());
            self.refresh_tabs();
        }
        let relayout = s.compact != self.settings.compact
            || s.tab_layout != self.settings.tab_layout
            || s.sidebar_width != self.settings.sidebar_width;
        self.settings = s;
        self.refresh_chrome();
        if relayout {
            self.apply_layout();
            self.refresh_tabs();
        }
        self.place_floats();
        if let Err(e) = save_json(&self.data.join(files::SETTINGS), &self.settings) {
            self.notice(e);
        }
    }

    /// Settings > 개인정보 > 인터넷 사용 기록 삭제. The engine part finishes later: `done(ok)`.
    pub fn clear_browsing(&mut self, history: bool, cookies: bool, cache: bool, downloads: bool, done: impl FnOnce(bool) + 'static) {
        let mut ok = true;
        if history {
            if let Some(h) = &self.history {
                ok &= h.clear().map_err(|e| crate::log::line(&e)).is_ok();
            }
        }
        if downloads {
            self.download_cmd(DlCmd::Clear, 0);
        }
        match self.pages.values().next() {
            Some(p) => crate::webview::profile::clear_data(&p.webview(), cookies, cache, move |r| done(ok && r)),
            // no page yet: nothing of the engine's is loaded to clear from here
            None => done(ok && !(cookies || cache)),
        }
    }

    /// The tab sidebar's edge was dropped at width `w`. `floating`: it was the slide-in panel.
    pub(super) fn side_resized(&mut self, w: f32, floating: bool) {
        let mut s = self.settings.clone();
        match side_drag(w) {
            SideDrag::Width(n) => s.sidebar_width = Some(n),
            // narrower than the minimum: the sidebar becomes the slide-in panel
            SideDrag::Collapse if !floating => s.compact = true,
            SideDrag::Collapse => {}
        }
        self.apply_settings(s);
        // the drag may end at the same width: put the bar back to its saved size
        self.apply_layout();
    }
}
