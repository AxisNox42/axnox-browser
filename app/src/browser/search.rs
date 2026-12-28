//! The center search bar.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CmdMode {
    Address,
    Tabs,
    Palette,
}

impl Browser {
    /// Shows the center search bar. `new`: accepting opens a new tab (unless the active tab
    /// is a blank new-tab page, which is used instead); else it navigates the active tab.
    pub(super) fn open_command(&mut self, new: bool) {
        self.cmd_mode = CmdMode::Address;
        let text = if new || self.active_is_blank() {
            String::new()
        } else {
            self.tabs.active().and_then(|a| self.tabs.get(a)).map(|t| address_text(&t.url)).unwrap_or_default()
        };
        // keyboard focus is in the page's window: typing must reach the bar
        if let Some(p) = self.active_page() {
            p.focus_parent();
        }
        self.address_focused = true;
        self.cmd_opened = Instant::now();
        self.last_typed.clear();
        let Some(ui) = self.ui() else { return };
        ui.global::<Bridge>().set_suggestions(chrome::suggest_model(&[], &|_| None));
        let ov = ui.global::<Overlay>();
        ov.set_sugg_index(-1);
        ov.set_cmd_new(new);
        ov.set_cmd_placeholder("".into());
        ov.set_cmd_text(text.into());
        if ov.get_cmd_open() {
            // already open: take focus again (new text is shown on the next open)
            ov.set_cmd_open(false);
        }
        ov.set_cmd_open(true);
        ov.set_cmd_peek(true);
        ov.set_menu_open(false);
        ov.set_dl_open(false);
    }

    pub(super) fn open_tab_search(&mut self) {
        self.open_command(false);
        self.cmd_mode = CmdMode::Tabs;
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_cmd_placeholder("열린 탭 검색".into());
            ov.set_cmd_text("".into());
        }
        self.suggest("");
        if let Some(ui) = self.ui() {
            if !self.tabs.list().is_empty() {
                ui.global::<Overlay>().set_sugg_index(0);
            }
        }
    }

    pub(super) fn open_palette(&mut self) {
        self.open_command(false);
        self.cmd_mode = CmdMode::Palette;
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            ov.set_cmd_placeholder("명령, 탭, 기록 검색… (> 로 명령만)".into());
            ov.set_cmd_text("".into());
        }
        self.suggest("");
    }

    pub(super) fn close_command(&mut self) {
        self.cmd_mode = CmdMode::Address;
        let Some(ui) = self.ui() else { return };
        let ov = ui.global::<Overlay>();
        if ov.get_cmd_open() {
            ov.set_cmd_open(false);
            ov.set_cmd_placeholder("".into());
            self.address_focused = false;
            self.refresh_chrome();
        }
    }

    fn find_axnox_exe(folder: &str, exe_name: &str) -> Option<std::path::PathBuf> {
        let mut cands = Vec::new();
        if let Ok(cur) = std::env::current_exe() {
            if let Some(parent) = cur.parent().and_then(|p| p.parent()) {
                cands.push(parent.join(folder).join(exe_name));
            }
        }
        #[cfg(windows)]
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = std::path::PathBuf::from(local);
            cands.push(local.join("Programs").join(folder).join(exe_name));
            cands.push(local.join(folder).join(exe_name));
        }
        cands.into_iter().find(|p| p.is_file())
    }

    fn run_palette_action(&mut self, action: &str) {
        if let Some(id) = action.strip_prefix("cmd:") {
            match id {
                "extensions" => self.open_internal(pages::EXTENSIONS),
                "reader-mode" => {
                    if let Some(p) = self.active_page() {
                        p.eval(include_str!("../inject/reader.js"));
                    }
                }
                "translate-page" => {
                    let url = self.tabs.active().and_then(|a| self.tabs.get(a)).map(|t| t.url.clone()).unwrap_or_default();
                    if url.starts_with("http://") || url.starts_with("https://") {
                        let enc: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
                        let target = format!("https://translate.google.com/translate?sl=auto&tl=ko&u={enc}");
                        self.open_tab(&target, false, true);
                    } else if let Some(ui) = self.ui() {
                        ui.set_notice("웹 페이지(http/https)에서만 번역할 수 있습니다".into());
                    }
                }
                "send-video" => {
                    let url = self.tabs.active().and_then(|a| self.tabs.get(a)).map(|t| t.url.clone()).unwrap_or_default();
                    if !url.is_empty() {
                        let _ = crate::clipboard::copy_text(&url);
                    }
                    let msg = if let Some(exe) = Self::find_axnox_exe("AxNox Video", "axnox-video.exe") {
                        let _ = std::process::Command::new(exe).spawn();
                        "주소를 복사하고 AxNox Video를 열었습니다"
                    } else {
                        "주소를 복사했습니다 (AxNox Video 실행 파일을 찾지 못했습니다)"
                    };
                    if let Some(ui) = self.ui() {
                        ui.set_notice(msg.into());
                    }
                }
                "ask-agent" => {
                    let msg = if let Some(exe) = Self::find_axnox_exe("AxNox Agent", "axnox-agent.exe") {
                        let _ = std::process::Command::new(exe).spawn();
                        "AxNox Agent를 열었습니다"
                    } else {
                        "AxNox Agent 실행 파일을 찾지 못했습니다"
                    };
                    if let Some(ui) = self.ui() {
                        ui.set_notice(msg.into());
                    }
                }
                _ => {
                    if let Some(c) = lepton::palette::COMMANDS.iter().find(|c| c.id == id) {
                        if let Some(s) = c.shortcut {
                            let from = self.tabs.active().unwrap_or(0);
                            self.key(from, s);
                        }
                    }
                }
            }
            return;
        }
        if let Some(raw_id) = action.strip_prefix("tab:") {
            if let Ok(id) = raw_id.parse::<TabId>() {
                self.activate(id);
                if let Some(p) = self.active_page() {
                    p.focus();
                }
            }
            return;
        }
        if let Some(url) = action.strip_prefix("url:") {
            self.submit(url);
        }
    }

    pub(super) fn command(&mut self, text: &str, new: bool) {
        let mode = std::mem::replace(&mut self.cmd_mode, CmdMode::Address);
        self.close_command();
        self.address_focused = false;
        if mode == CmdMode::Palette {
            if text.starts_with("cmd:") || text.starts_with("tab:") || text.starts_with("url:") {
                self.run_palette_action(text);
                return;
            }
            let hist = self.history.as_ref().and_then(|h| h.suggest(text, tuning::SUGGESTIONS).ok()).unwrap_or_default();
            let items = lepton::palette::query(text, self.tabs.list(), &self.bookmarks.items, &hist, tuning::SUGGESTIONS, cfg!(target_os = "macos"));
            if let Some(first) = items.first() {
                self.run_palette_action(&first.action);
            } else if !text.trim().is_empty() && !text.trim_start().starts_with('>') {
                self.submit(text);
            }
            return;
        }
        if mode == CmdMode::Tabs {
            let q = text.trim().to_lowercase();
            let hit = self
                .tabs
                .list()
                .iter()
                .find(|t| t.url == text)
                .or_else(|| {
                    self.tabs.list().iter().find(|t| q.is_empty() || t.title.to_lowercase().contains(&q) || t.url.to_lowercase().contains(&q))
                })
                .map(|t| t.id);
            if let Some(id) = hit {
                self.activate(id);
                if let Some(p) = self.active_page() {
                    p.focus();
                }
            }
            return;
        }
        let url = resolve_input(text, &self.settings.search);
        if url.is_empty() {
            return;
        }
        if new && !self.active_is_blank() {
            self.open_tab(&url, false, true);
            if let Some(p) = self.active_page() {
                p.focus();
            }
        } else {
            self.submit(text);
        }
    }

    /// Ctrl+L, F6, Alt+D, a click on the address: the center bar with this page's address.
    pub(super) fn focus_address(&mut self) {
        self.open_command(false);
    }

    /// Opens `url` in tab `id`.
    pub(super) fn submit_url(&mut self, id: TabId, url: &str) {
        if let Some(t) = self.tabs.get_mut(id) {
            t.url = url.to_string();
        }
        match self.pages.get(&id) {
            Some(p) => {
                p.navigate(url);
                p.focus();
            }
            None => self.create_page(id, url),
        }
        self.refresh_chrome();
    }

    pub(super) fn submit(&mut self, text: &str) {
        let url = resolve_input(text, &self.settings.search);
        if url.is_empty() {
            return;
        }
        self.address_focused = false;
        match self.tabs.active() {
            Some(id) => self.submit_url(id, &url),
            None => {
                self.open_tab(&url, false, true);
            }
        }
    }

    /// Suggestions for what is in the search bar, and the rest of the most likely address.
    pub(super) fn suggest(&mut self, text: &str) {
        if self.cmd_mode == CmdMode::Palette {
            let trimmed = text.trim();
            let hist = if trimmed.is_empty() || trimmed.starts_with('>') {
                Vec::new()
            } else {
                self.history.as_ref().and_then(|h| h.suggest(trimmed, tuning::SUGGESTIONS).ok()).unwrap_or_default()
            };
            let items = lepton::palette::query(text, self.tabs.list(), &self.bookmarks.items, &hist, tuning::SUGGESTIONS, cfg!(target_os = "macos"));
            let Some(ui) = self.ui() else { return };
            let br = ui.global::<Bridge>();
            br.set_suggestions(chrome::palette_model(&items, &|u| self.icon_for(u)));
            br.set_completion("".into());
            br.set_completion_for(text.into());
            br.set_completion_from(0);
            br.set_completion_to(0);
            br.set_completion_seq(br.get_completion_seq() + 1);
            ui.global::<Overlay>().set_sugg_index(if items.is_empty() { -1 } else { 0 });
            return;
        }
        if self.cmd_mode == CmdMode::Tabs {
            let q = text.trim().to_lowercase();
            let list: Vec<lepton::history::Suggestion> = self
                .tabs
                .list()
                .iter()
                .filter(|t| q.is_empty() || t.title.to_lowercase().contains(&q) || t.url.to_lowercase().contains(&q))
                .take(tuning::SUGGESTIONS)
                .map(|t| lepton::history::Suggestion {
                    url: t.url.clone(),
                    title: if t.title.is_empty() { t.url.clone() } else { t.title.clone() },
                })
                .collect();
            let Some(ui) = self.ui() else { return };
            let br = ui.global::<Bridge>();
            br.set_suggestions(chrome::suggest_model(&list, &|u| self.icon_for(u)));
            br.set_completion("".into());
            br.set_completion_for(text.into());
            br.set_completion_from(0);
            br.set_completion_to(0);
            br.set_completion_seq(br.get_completion_seq() + 1);
            ui.global::<Overlay>().set_sugg_index(if list.is_empty() { -1 } else { 0 });
            return;
        }
        let list = self.history.as_ref().and_then(|h| h.suggest(text, tuning::SUGGESTIONS).ok()).unwrap_or_default();
        // deleting (Backspace over the filled-in part) never fills in again
        let deleting = text.len() <= self.last_typed.len() && self.last_typed.starts_with(text);
        self.last_typed = text.to_string();
        let fill = if deleting { None } else { inline_completion(text, &list) }.unwrap_or_default();
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        br.set_suggestions(chrome::suggest_model(&list, &|u| self.icon_for(u)));
        br.set_completion_to(fill.len() as i32);
        br.set_completion(fill.into());
        br.set_completion_for(text.into());
        br.set_completion_from(text.len() as i32);
        br.set_completion_seq(br.get_completion_seq() + 1);
    }

    /// The search bar took or gave up the keyboard.
    pub(super) fn address_focus(&mut self, on: bool) {
        self.address_focused = on;
        if on {
            // Windows keyboard focus is still in the page's window after a click on the
            // chrome: hand it to the main window so typing reaches the bar.
            if let Some(p) = self.active_page() {
                p.focus_parent();
            }
        } else {
            self.refresh_chrome();
            if let Some(p) = self.active_page() {
                p.focus();
            }
        }
    }

    /// The main window lost the keyboard (a click in the page).
    pub(super) fn chrome_blur(&mut self) {
        // a blank new-tab page has nothing to click: its own focus on load must not close
        // the bar (PageEv::Focused hands focus back)
        if self.cmd_opened.elapsed() > tuning::SEARCH_GRACE && !self.active_is_blank() {
            self.close_command();
        }
        // a click in the page puts the open-at-start tab panel away (not the page's own
        // focus while starting up)
        if self.start.elapsed() > tuning::START_GRACE {
            if let Some(ui) = self.ui() {
                ui.global::<Overlay>().set_peek_tabs(false);
                ui.global::<Overlay>().set_cmd_peek(false);
            }
        }
    }

    /// The user went to another app: open menus and lists go, and with them the compact panel
    /// they hold out (like any other program's menus).
    pub(super) fn left_front(&mut self) {
        self.close_page_menu(false);
        self.let_panels_go();
    }

    /// A click in a page puts menus away even when the page had the keyboard all along (then
    /// there is no focus change to tell).
    pub(super) fn page_press(&mut self, x: f32, y: f32) {
        if let Some(&[hx, hy, hw, hh]) = self.holes.get(extensions::POPUP_HOLE) {
            // the extension's popup is a page as well
            if x >= hx && x < hx + hw && y >= hy && y < hy + hh {
                return;
            }
        }
        self.let_panels_go();
    }

    fn let_panels_go(&self) {
        self.close_overlays();
        if let Some(ui) = self.ui() {
            let ov = ui.global::<Overlay>();
            if ov.get_dl_bar() {
                ov.set_dl_open(false);
            }
            ov.set_peek_tabs(false);
            ov.set_cmd_peek(false);
        }
    }

    /// Links from other apps: like typing them in the search bar (closes it, uses an empty
    /// new tab).
    pub(super) fn open_links(&mut self, urls: &[String]) {
        for u in urls {
            self.command(u, true);
        }
        if let Some(h) = self.owner() {
            platform::bring_to_front(h);
        }
    }
}
