//! What is kept between runs, and the end of a run.
use super::*;

impl Browser {
    /// Saved Space tabs always come back (asleep); one-time tabs only with `temporary`.
    /// `show`: open something (the last tab if it came back, else a new tab); false when the
    /// command line opens pages itself.
    pub fn restore(&mut self, s: &Session, temporary: bool, show: bool) {
        let now = self.now();
        let ids: Vec<Option<TabId>> = s
            .tabs
            .iter()
            .map(|t| (t.pinned || temporary).then(|| self.tabs.open_discarded(&t.url, &t.title, t.pinned, now)))
            .collect();
        // split groups come back as they were (pages load when shown); floating windows
        // open again once the main window shows a tab
        self.board = Board::from_session(&s.groups, &s.floats, &|i| ids.get(i).copied().flatten());
        let floats: Vec<(TabId, Rect)> = self.board.floats().iter().map(|f| (f.tab, f.rect)).collect();
        for (id, _) in &floats {
            self.board.unfloat(*id);
        }
        if !show {
            self.refresh_tabs();
        } else {
            match ids.get(s.active).copied().flatten().filter(|id| !floats.iter().any(|f| f.0 == *id)) {
                Some(id) => self.activate(id),
                None => self.blank_tab(),
            }
        }
        for (id, r) in floats {
            self.float_tab(id, Some(r), false);
        }
    }

    pub fn session(&self) -> Session {
        let list = self.tabs.list();
        let (groups, floats) = self.board.to_session(&|id| list.iter().position(|t| t.id == id));
        Session {
            tabs: list.iter().map(|t| SessionTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned }).collect(),
            active: self.tabs.active().and_then(|a| list.iter().position(|t| t.id == a)).unwrap_or(0),
            groups,
            floats,
            ..Session::default()
        }
    }

    pub fn save_session(&self) {
        let now = self.session();
        if self.saved_session.borrow().as_ref() == Some(&now) {
            return;
        }
        match save_json(&self.data.join(files::SESSION), &now) {
            Ok(()) => *self.saved_session.borrow_mut() = Some(now),
            Err(e) => self.notice(e),
        }
    }

    pub(super) fn changed(&self) {
        self.save_timer.start(TimerMode::SingleShot, tuning::SAVE_DELAY, || push(Ev::SaveSession));
    }

    /// Closes every page before the window goes away.
    pub fn shutdown(&mut self) {
        self.save_session();
        // running downloads stop with the app: cancel them (removes the partial files)
        let running: Vec<u64> = self.dls.items.iter().filter(|r| r.state.active()).map(|r| r.id).collect();
        for id in running {
            dl::cancel(id);
            if let Some(r) = self.dls.get_mut(id) {
                r.state = DlState::Failed;
                r.reason = "앱이 닫혀 중단됨".into();
            }
        }
        self.save_downloads();
        self.ext_shutdown();
        self.parked.clear();
        self.cover_end();
        for (_, w) in self.floats.drain() {
            let _ = w.ui.hide();
        }
        self.tick_timer.stop();
        self.save_timer.stop();
        self.pages.clear();
    }
}
