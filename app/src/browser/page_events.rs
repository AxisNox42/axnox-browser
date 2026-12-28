//! What pages report.
use super::*;

impl Browser {
    pub(super) fn page_event(&mut self, id: TabId, pe: PageEv) {
        let now = self.now();
        let active = self.tabs.active() == Some(id);
        match pe {
            PageEv::Url(url) => {
                self.loading_answered(id);
                self.dual_loaded(id);
                if let Some(t) = self.tabs.get_mut(id) {
                    t.url = url.clone();
                }
                if self.scroll_back.remove(&id) {
                    if let (Some((at, y)), Some(p)) = (self.scrolls.get(&id), self.pages.get(&id)) {
                        if *at == url && *y > 0.0 {
                            p.eval(&format!("{}({y})", include_str!("../inject/scrollback.js").trim_end()));
                        }
                    }
                }
                if let Some(h) = self.history.as_ref().filter(|_| self.settings.save_history) {
                    let title = self.tabs.get(id).map(|t| t.title.clone()).unwrap_or_default();
                    let _ = h.visit(&url, &title, unix_now());
                }
                self.changed();
            }
            PageEv::Title(title) => {
                if !title.is_empty() {
                    self.popups.remove(&id);
                }
                if let Some(w) = self.floats.get(&id) {
                    w.ui.set_page_title(title.as_str().into());
                }
                if let Some(t) = self.tabs.get_mut(id) {
                    t.title = title.clone();
                    if let Some(h) = &self.history {
                        let _ = h.set_title(&t.url, &title);
                    }
                }
                self.changed();
            }
            PageEv::Favicon(bytes) => {
                let Some(key) = self.tabs.get(id).map(|t| chrome::icon_key(&t.url)) else { return };
                if !chrome::icon_file_ok(&key) {
                    return;
                }
                match chrome::decode_icon(&bytes) {
                    Some(img) => {
                        // kept on disk so sleeping and restored tabs show it after a restart
                        let dir = self.data.join(files::FAVICONS);
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::fs::write(dir.join(format!("{key}.png")), &bytes);
                        self.icons.borrow_mut().insert(key, Some(img));
                    }
                    // an empty icon right after a navigation: keep what the site had before
                    None => return,
                }
                self.changed();
            }
            PageEv::Painted(seq) => {
                self.cover_painted(id, seq);
                return;
            }
            PageEv::Slow => {
                self.loading_slow(id);
                return;
            }
            PageEv::Reveal => {
                if self.unpainted.contains(&id) && self.loading_enough(id) {
                    self.unpainted.remove(&id);
                    self.reveal(id);
                }
                return;
            }
            PageEv::Loading(on) => {
                self.meta.entry(id).or_default().loading = on;
                if !on && self.unpainted.remove(&id) {
                    self.reveal(id);
                }
                if !on {
                    self.dual_loaded(id);
                    self.refresh_eco();
                }
            }
            PageEv::CheckHistory => {
                if let Some((back, forward)) = self.pages.get(&id).and_then(Page::history) {
                    let m = self.meta.entry(id).or_default();
                    m.back = back;
                    m.forward = forward;
                }
            }
            PageEv::History { back, forward } => {
                let m = self.meta.entry(id).or_default();
                m.back = back;
                m.forward = forward;
            }
            PageEv::NewWindow(url, popup) => {
                self.open_popup(id, &url, popup.as_deref());
                return;
            }
            PageEv::CloseWindow => {
                self.close_by_page(id);
                return;
            }
            PageEv::FullScreen(on) => {
                if active {
                    if let Some(ui) = self.ui() {
                        ui.set_fullscreen(on);
                        ui.window().set_fullscreen(on);
                    }
                }
            }
            PageEv::Audible(on) => self.tabs.set_audible(id, on, now),
            PageEv::Pip(cmd) => self.pip_event(id, cmd),
            PageEv::FormDirty(on) => {
                self.tabs.set_form_dirty(id, on, now);
                self.sync_dual();
            }
            PageEv::Scrolled(y) => {
                if let Some(t) = self.tabs.get(id) {
                    self.scrolls.insert(id, (t.url.clone(), y));
                }
                return;
            }
            PageEv::Menu(m) => return self.page_menu(id, m),
            PageEv::DualLink(url) => return self.dual_link(id, &url),
            PageEv::OpenLink(url, front) => {
                self.open_tab(&url, true, front);
                return;
            }
            PageEv::Gesture(a) => return self.gesture(id, a),
            PageEv::Captured(png, copy) => return self.captured(id, png, copy),
            PageEv::Found(at, of) => return self.found(id, at, of),
            PageEv::FindPress => return self.find_again(id),
            PageEv::Focused => {
                self.close_overlays();
                self.close_page_menu(true);
                // the blank new-tab page took focus as it loaded: typing goes to the open bar
                let bar_open = self.ui().is_some_and(|ui| ui.global::<Overlay>().get_cmd_open());
                if bar_open && active && self.active_is_blank() {
                    if let Some(p) = self.pages.get(&id) {
                        p.focus_parent();
                    }
                }
                // a click in another pane of the split makes it the active tab
                if !active && self.shown.contains(&id) {
                    self.board.set_focus(id);
                    self.activate(id);
                }
                if self.board.float_of(id).is_some() {
                    self.board.raise(id);
                }
                return;
            }
            PageEv::StoreAdd(url) => return self.ext_from_store(&url),
            // only the extension popup sends it
            PageEv::ExtPopup(_) => return,
            PageEv::Ipc(body) => {
                crate::settings_ipc::handle(self, id, &body);
                return;
            }
        }
        if active {
            self.refresh_chrome();
        } else {
            self.refresh_tabs();
        }
    }
}
