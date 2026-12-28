//! Dual tab: links clicked in the first pane of a split open in the second one
//! (docs/Plans/2026-12-23_dual-tab_plan.md). Which clicks count: `inject/duallink.js` and
//! `lepton::duallink`.
use super::*;
use crate::DualCmd;

const DUAL_JS: &str = include_str!("../inject/duallink.js");
const TWO_ONLY: &str = "듀얼탭은 두 칸일 때만 쓸 수 있습니다. 나누기를 풀고 다시 시도해 주세요.";

#[cfg(all(windows, feature = "cef"))]
use crate::webview::set_dual as tell_engine;
#[cfg(not(all(windows, feature = "cef")))]
fn tell_engine(_: TabId, _: Option<bool>) {}

impl Browser {
    /// Tells the pages which of them send their links to the other pane.
    pub(super) fn sync_dual(&mut self) {
        if !chrome::DUAL {
            return;
        }
        let now: Vec<(TabId, bool)> = self
            .board
            .link_sources()
            .into_iter()
            // what the page's scripts do after typing (signing in) stays in this pane
            .map(|t| (t, !self.tabs.get(t).is_some_and(|t| t.form_dirty)))
            .collect();
        if now == self.dual_sources {
            return;
        }
        let was = std::mem::replace(&mut self.dual_sources, now.clone());
        for (t, _) in was.iter().filter(|(t, _)| !now.iter().any(|(n, _)| n == t)) {
            tell_engine(*t, None);
            self.dual_script(*t, false);
        }
        for (t, scripts) in &now {
            tell_engine(*t, Some(*scripts));
            if !was.iter().any(|(w, _)| w == t) {
                self.dual_script(*t, true);
            }
        }
    }

    fn dual_script(&self, id: TabId, on: bool) {
        if let Some(p) = self.pages.get(&id) {
            p.eval(&format!("({})({on})", DUAL_JS.trim_end()));
        }
    }

    /// A new document in a pane: it knows nothing yet.
    pub(super) fn dual_loaded(&self, id: TabId) {
        if self.dual_sources.iter().any(|(t, _)| *t == id) {
            self.dual_script(id, true);
        }
    }

    /// A link was clicked in pane `id`.
    pub(super) fn dual_link(&mut self, id: TabId, url: &str) {
        if !lepton::duallink::is_web(url) {
            return;
        }
        let Some(to) = self.board.link_target(id) else {
            // turned off in the same moment: an ordinary link
            if let Some(p) = self.pages.get(&id) {
                p.navigate(url);
            }
            return;
        };
        // something half written over there: that tab stays in the list and a new one takes the pane
        if self.tabs.get(to).is_some_and(|t| t.form_dirty) {
            let new = self.open_tab(url, true, false);
            self.board.replace(to, new);
            self.activate(new);
            self.notice_short("옆 화면에 쓰던 글이 있어 그 탭은 탭 목록에 남겨 두었습니다");
            return self.dual_changed();
        }
        crate::log::line(&format!("dual: {id} -> {to}"));
        self.activate(to);
        self.submit_url(to, url);
    }

    /// "듀얼탭으로 보기": `id` first, an empty second pane that waits for a link.
    pub(super) fn dual_tab(&mut self, id: TabId) {
        if self.board.float_of(id).is_some() {
            self.unfloat_tab(id);
        }
        if let Some((g, linked)) = self.board.group_of(id).map(|g| (g.id, g.linked)) {
            if linked {
                self.activate(id);
                return self.notice_short("이미 듀얼탭입니다");
            }
            if !self.board.set_linked(g, true) {
                return self.notice(TWO_ONLY);
            }
            self.activate(id);
            return self.dual_changed();
        }
        self.dual_beside(id, pages::DUAL);
        self.activate(id);
    }

    /// "듀얼탭으로 열기" on a link of page `id`.
    pub(super) fn dual_open(&mut self, id: TabId, url: &str) {
        match self.board.group_of(id).map(|g| g.id) {
            Some(g) => {
                if !self.board.set_linked(g, true) {
                    return self.notice(TWO_ONLY);
                }
                self.dual_changed();
                self.dual_link(id, url);
            }
            None => self.dual_beside(id, url),
        }
    }

    /// Can a link of `id` open beside it: alone, or the first of two panes.
    pub(super) fn dual_fits(&self, id: TabId) -> bool {
        chrome::DUAL
            && self.board.float_of(id).is_none()
            && self.board.group_of(id).is_none_or(|g| self.board.pair(g.id).is_some_and(|(a, _)| a == id))
    }

    fn dual_beside(&mut self, id: TabId, url: &str) {
        self.activate(id);
        let new = self.open_tab(url, true, false);
        // works whatever splitting is set to do (floating windows, one split only)
        if let Ok(g) = self.board.split(id, new, Side::Right, SplitMode::Simple) {
            self.board.set_linked(g, true);
        }
        self.activate(new);
        self.dual_changed();
    }

    /// The buttons on the divider.
    pub(super) fn dual_cmd(&mut self, cmd: DualCmd) {
        let Some(g) = self.tabs.active().and_then(|a| self.board.group_of(a)).map(|g| (g.id, g.linked)) else { return };
        match cmd {
            DualCmd::Swap => {
                self.board.swap(g.0);
                self.show_active();
            }
            DualCmd::Link => {
                self.board.set_linked(g.0, !g.1);
                // no notice: its line would push the button away from under the pointer
            }
            DualCmd::Ungroup => return self.ungroup(),
        }
        self.dual_changed();
    }

    fn dual_changed(&mut self) {
        self.sync_dual();
        self.refresh_panes();
        self.changed();
    }
}
