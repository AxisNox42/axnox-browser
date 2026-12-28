//! The download list and panel.
use super::*;

impl Browser {
    /// The folder downloads go to.
    pub fn download_dir(&self) -> Option<String> {
        self.settings.download_dir.clone().or_else(dl::system_folder)
    }

    pub fn owner(&self) -> Option<platform::Hwnd> {
        self.ui().and_then(|ui| platform::main_hwnd(ui.window()))
    }

    pub(super) fn save_downloads(&self) {
        if self.private {
            return;
        }
        let _ = save_json(&self.data.join(files::DOWNLOADS), &self.dls);
    }

    pub(super) fn check_missing(&mut self) {
        self.missing = self
            .dls
            .items
            .iter()
            .filter(|r| r.state == DlState::Done && !std::path::Path::new(&r.path).exists())
            .map(|r| r.id)
            .collect();
    }

    pub(super) fn refresh_downloads(&self) {
        let Some(ui) = self.ui() else { return };
        let br = ui.global::<Bridge>();
        let speeds = &self.speeds;
        let missing = &self.missing;
        let rows = chrome::download_rows(&self.dls, &|id| speeds.get(&id).and_then(Speed::rate), &|id| missing.contains(&id));
        if let Some(m) = chrome::set_rows(br.get_downloads(), rows) {
            br.set_downloads(m);
        }
        br.set_dl_active(self.dls.active() as i32);
        br.set_dl_progress(self.dls.overall().unwrap_or(-1.0));
        if self.dls.items.is_empty() {
            ui.global::<Overlay>().set_dl_open(false);
        }
    }

    /// Opens the panel at the page's top right corner (`toggle`: closes it if open).
    pub(super) fn show_downloads(&mut self, toggle: bool) {
        let Some(ui) = self.ui() else { return };
        let ov = ui.global::<Overlay>();
        if toggle && ov.get_dl_open() {
            ov.set_dl_open(false);
            return;
        }
        ov.set_dl_bar(false);
        ov.set_dl_x(ui.get_cx() + ui.get_cw() - 8.0);
        ov.set_dl_y(ui.get_cy() + 8.0);
        ov.set_menu_open(false);
        self.check_missing();
        self.refresh_downloads();
        self.dl_opened = Instant::now();
        ov.set_dl_open(true);
    }

    /// A download is over (done, failed, cancelled): its tab may sleep or close again.
    pub(super) fn download_over(&mut self, id: u64) {
        self.speeds.remove(&id);
        let Some(tab) = self.dl_tab.remove(&id) else { return };
        if self.dl_tab.values().any(|&t| t == tab) {
            return;
        }
        self.tabs.set_downloading(tab, false, self.now());
        self.parked.remove(&tab);
    }

    pub(super) fn download_event(&mut self, e: DlEv) {
        match e {
            DlEv::Started { id, tab, url, path, total } => {
                self.dls.add(Record { id, url, path, total, started: unix_now(), ..Default::default() });
                self.speeds.insert(id, Speed::default());
                self.dl_tab.insert(id, tab);
                self.tabs.set_downloading(tab, true, self.now());
                // a link opened a new tab only to download: that empty tab goes away
                let popup = self.popups.get(&tab).is_some_and(|t| t.elapsed() < tuning::POPUP_DOWNLOAD);
                if popup && self.tabs.get(tab).is_some_and(|t| t.title.is_empty()) {
                    self.remove_tab(tab);
                }
                self.save_downloads();
                if !self.settings.download_ask {
                    self.show_downloads(false);
                } else {
                    self.refresh_downloads();
                }
            }
            DlEv::Ask(id) => {
                let start = self.dls.get(id).map(|r| r.path.clone()).unwrap_or_default();
                match dl::ask_save_path(self.owner(), &start) {
                    Some(p) => {
                        dl::answer(id, Some(&p));
                        if let Some(r) = self.dls.get_mut(id) {
                            r.path = p;
                        }
                        self.save_downloads();
                        self.show_downloads(false);
                    }
                    None => {
                        dl::answer(id, None);
                        self.dls.items.retain(|r| r.id != id);
                        self.download_over(id);
                        self.save_downloads();
                        self.refresh_downloads();
                    }
                }
            }
            DlEv::Progress { id, received, total } => {
                let Some(r) = self.dls.get_mut(id) else { return };
                r.received = received;
                if total.is_some() {
                    r.total = total;
                }
                let t = self.start.elapsed().as_secs_f64();
                self.speeds.entry(id).or_default().sample(t, received);
                if self.dl_drawn.elapsed() >= tuning::PROGRESS_EVERY {
                    self.dl_drawn = Instant::now();
                    self.refresh_downloads();
                }
            }
            DlEv::State { id, state, reason, path, received, total } => {
                let Some(r) = self.dls.get_mut(id) else {
                    self.download_over(id);
                    return;
                };
                // (re)started by the engine: the speed so far no longer says anything
                if state == DlState::Running {
                    self.speeds.insert(id, Speed::default());
                }
                r.state = state;
                r.reason = reason;
                r.received = received;
                if total.is_some() {
                    r.total = total;
                }
                if !path.is_empty() {
                    r.path = path;
                }
                if !state.active() {
                    self.download_over(id);
                    // a failed one keeps its operation: "retry" may resume it
                    if state != DlState::Failed {
                        dl::forget(id);
                    }
                }
                self.missing.remove(&id);
                self.save_downloads();
                self.refresh_downloads();
            }
        }
    }

    pub(super) fn download_cmd(&mut self, cmd: DlCmd, id: u64) {
        let path = self.dls.get(id).map(|r| r.path.clone()).unwrap_or_default();
        match cmd {
            DlCmd::Open => {
                if std::path::Path::new(&path).exists() {
                    platform::open_file(std::path::Path::new(&path));
                    if let Some(ui) = self.ui() {
                        ui.global::<Overlay>().set_dl_open(false);
                    }
                } else {
                    self.missing.insert(id);
                }
            }
            DlCmd::Folder => dl::show_in_folder(&path),
            DlCmd::Pause => dl::pause(id),
            DlCmd::Resume => {
                if !dl::resume(id) {
                    self.download_cmd(DlCmd::Retry, id);
                    return;
                }
            }
            DlCmd::Cancel => dl::cancel(id),
            DlCmd::Retry => {
                if dl::resume(id) {
                    return;
                }
                let Some(url) = self.dls.get(id).map(|r| r.url.clone()) else { return };
                dl::forget(id);
                self.dls.items.retain(|r| r.id != id);
                // asking the page for the file again starts a new download
                match self.active_page() {
                    Some(p) if !url.is_empty() => p.navigate(&url),
                    _ if !url.is_empty() => {
                        self.open_tab(&url, false, false);
                    }
                    _ => {}
                }
                self.save_downloads();
            }
            DlCmd::Remove => {
                if self.dls.remove(id) {
                    dl::forget(id);
                    self.save_downloads();
                }
            }
            DlCmd::Clear => {
                for r in self.dls.items.iter().filter(|r| !r.state.active()) {
                    dl::forget(r.id);
                }
                self.dls.clear_finished();
                self.save_downloads();
            }
            DlCmd::OpenDir => platform::open_folder(self.download_dir().map(PathBuf::from)),
            DlCmd::Panel => {
                self.dl_opened = Instant::now();
                self.check_missing();
            }
        }
        self.refresh_downloads();
    }

    /// False (and a warning) the first time the window closes while downloads run.
    pub fn confirm_quit(&mut self) -> bool {
        let n = self.dls.active();
        if n == 0 || self.quit_armed.is_some_and(|t| t.elapsed() < tuning::QUIT_CONFIRM) {
            return true;
        }
        self.quit_armed = Some(Instant::now());
        self.notice(format!("다운로드 {n}개가 진행 중입니다 — {}초 안에 한 번 더 닫으면 취소하고 종료합니다", tuning::QUIT_CONFIRM.as_secs()));
        false
    }
}
