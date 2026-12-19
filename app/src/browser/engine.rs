//! The downloadable engine as the browser shows it: one state ([`EngineUi`]), the banner and the
//! settings card computed from it, and one way in for commands ([`EngineCmd`]).
//! See docs/Plans/2026-12-13_engine-download_ui.md.
use super::Browser;
use slint::ComponentHandle;
use crate::engine_fetch;
use lepton::engine_pkg::State;
use serde_json::{json, Value};
use std::mem::discriminant;

/// The engine this process runs on (fixed until the next start).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
    /// The downloaded Lepton engine (CEF).
    Cef,
    /// The previous build of the same CEF release while the new engine downloads (an engine
    /// rebuild such as 158.0.7 → 158.0.7-codecs): only a restart banner once it is ready.
    Previous,
    /// WebView2 while the Lepton engine isn't there yet: fetch it.
    Fallback,
    /// A WebView2 development build: nothing to fetch.
    WebView2,
}

impl Running {
    pub fn now() -> Running {
        if cfg!(feature = "cef") {
            if engine_fetch::on_previous() { Running::Previous } else { Running::Cef }
        } else if engine_fetch::wanted() {
            Running::Fallback
        } else {
            Running::WebView2
        }
    }

    pub fn name(self) -> String {
        match self {
            Running::Cef => format!("Lepton 엔진 (Chromium {})", lepton::engine_pkg::builtin().version),
            Running::Previous => format!(
                "Lepton 엔진 (Chromium {}, 새 엔진 받는 중)",
                std::env::var(engine_fetch::RUNNING_ENV).unwrap_or_default()
            ),
            Running::Fallback => "Microsoft Edge WebView2 (임시)".into(),
            Running::WebView2 => "Microsoft Edge WebView2".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineCmd {
    /// The banner's or the card's button: whatever the state offers (restart / try again).
    Action,
    Retry,
    Restart,
    Hide,
    OpenFolder,
}

#[derive(Debug, Clone)]
pub struct EngineUi {
    pub running: Running,
    pub state: State,
    /// The banner's X; shows again when the state changes kind (not on every percent).
    pub hidden: bool,
}

/// What the banner shows: text, percent (-1 none, 101 busy) and the button ("" none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarLook {
    pub text: String,
    pub percent: i32,
    pub action: &'static str,
}

impl EngineUi {
    pub fn new(running: Running) -> EngineUi {
        let fetching = matches!(running, Running::Fallback | Running::Previous);
        let state = if fetching { State::Missing } else { State::Ready };
        EngineUi { running, state, hidden: false }
    }

    /// The state's button, if any.
    pub fn action(&self) -> Option<EngineCmd> {
        if !matches!(self.running, Running::Fallback | Running::Previous) {
            return None;
        }
        match self.state {
            State::Ready => Some(EngineCmd::Restart),
            State::Failed(_) => Some(EngineCmd::Retry),
            _ => None,
        }
    }

    /// The banner, or `None` when it isn't shown.
    pub fn bar(&self) -> Option<BarLook> {
        if self.hidden {
            return None;
        }
        if self.running == Running::Previous {
            // the old engine works fine meanwhile: say nothing until the new one can be used
            return (self.state == State::Ready).then(|| BarLook {
                text: "새 Lepton 엔진(동영상 코덱 포함)이 준비됐습니다. 다시 시작하면 바뀝니다".into(),
                percent: -1,
                action: "다시 시작",
            });
        }
        if self.running != Running::Fallback {
            return None;
        }
        let (text, percent) = match &self.state {
            State::Missing => ("Lepton 엔진을 준비하고 있습니다".to_string(), 101),
            State::Downloading { got, total } => {
                let p = self.state.percent().map_or(101, i32::from);
                let size = if *total > 0 { format!(" ({} / {}MB)", got / 1_000_000, total / 1_000_000) } else { String::new() };
                (format!("{}{size} · 다 받으면 더 가벼운 Lepton 엔진으로 바뀝니다", self.state.label()), p)
            }
            State::Verifying | State::Unpacking => (format!("{}…", self.state.label()), 101),
            State::Ready => ("Lepton 엔진이 준비됐습니다. 다시 시작하면 바뀝니다 (사이트 로그인은 한 번 다시 해야 합니다)".to_string(), -1),
            State::Failed(why) => (format!("Lepton 엔진을 받지 못했습니다 — {why} · 잠시 뒤 다시 시도합니다"), -1),
        };
        let action = match self.action() {
            Some(EngineCmd::Restart) => "다시 시작",
            Some(EngineCmd::Retry) => "다시 받기",
            _ => "",
        };
        Some(BarLook { text, percent, action })
    }

    /// A new state from the worker; a different kind of state brings the banner back.
    pub fn update(&mut self, s: State) {
        if discriminant(&s) != discriminant(&self.state) {
            self.hidden = false;
        }
        self.state = s;
    }

    /// For the settings and welcome pages (`window.axnoxEngine`).
    pub fn json(&self) -> Value {
        let m = lepton::engine_pkg::builtin();
        json!({
            "running": self.running.name(),
            "fallback": self.running == Running::Fallback,
            "version": m.version,
            "label": if self.running == Running::Cef || self.running == Running::WebView2 { "사용 중".into() } else { self.state.label() },
            "percent": self.state.percent(),
            "action": match self.action() { Some(EngineCmd::Restart) => "restart", Some(EngineCmd::Retry) => "retry", _ => "" },
            "folderBytes": folder_bytes(),
        })
    }
}

/// The size of the engine folder (all versions), for the settings card.
fn folder_bytes() -> u64 {
    fn walk(p: &std::path::Path) -> u64 {
        let Ok(rd) = std::fs::read_dir(p) else { return 0 };
        rd.flatten()
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() => walk(&e.path()),
                Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
                Err(_) => 0,
            })
            .sum()
    }
    walk(&lepton::engine_pkg::root())
}

impl Browser {
    pub(crate) fn engine_json(&self) -> Value {
        self.eng_ui.json()
    }

    pub(super) fn engine_event(&mut self, s: State) {
        self.eng_ui.update(s);
        self.engine_dirty = true;
    }

    pub(crate) fn engine_cmd(&mut self, cmd: EngineCmd) {
        let cmd = if cmd == EngineCmd::Action { self.eng_ui.action().unwrap_or(EngineCmd::Hide) } else { cmd };
        match cmd {
            EngineCmd::Action => {}
            EngineCmd::Hide => self.eng_ui.hidden = true,
            EngineCmd::Retry => {
                self.eng_ui.update(State::Missing);
                engine_fetch::retry();
            }
            EngineCmd::OpenFolder => crate::platform::open_folder(Some(lepton::engine_pkg::root())),
            EngineCmd::Restart => {
                if !self.confirm_quit() {
                    return;
                }
                self.shutdown();
                match engine_fetch::restart(self.data_dir.as_deref()) {
                    Ok(()) => {
                        let _ = slint::quit_event_loop();
                        return;
                    }
                    Err(e) => self.notice(e),
                }
            }
        }
        self.engine_dirty = true;
    }

    /// Called on `Ev::Flush`: the banner and open settings/welcome tabs.
    pub(super) fn engine_flush(&mut self) {
        if !std::mem::take(&mut self.engine_dirty) {
            return;
        }
        if let Some(ui) = self.ui() {
            let b = self.eng_ui.bar();
            ui.global::<crate::Bridge>().set_engine_bar(crate::EngineBarData {
                shown: b.is_some(),
                text: b.as_ref().map(|b| b.text.as_str()).unwrap_or("").into(),
                percent: b.as_ref().map_or(-1, |b| b.percent),
                action: b.as_ref().map_or("", |b| b.action).into(),
            });
        }
        let js = format!("window.axnoxEngine && window.axnoxEngine({})", self.eng_ui.json());
        for t in self.tabs.list() {
            if crate::pages::is_internal(&t.url) {
                if let Some(p) = self.pages.get(&t.id) {
                    p.eval(&js);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(s: State) -> EngineUi {
        EngineUi { running: Running::Fallback, state: s, hidden: false }
    }

    #[test]
    fn banner_only_while_on_the_fallback() {
        assert!(EngineUi::new(Running::Cef).bar().is_none());
        assert!(EngineUi::new(Running::WebView2).bar().is_none());
        assert!(EngineUi::new(Running::Fallback).bar().is_some());
    }

    #[test]
    fn on_the_previous_engine_only_the_ready_banner() {
        let mut e = EngineUi::new(Running::Previous);
        assert_eq!(e.state, State::Missing);
        assert!(e.bar().is_none());
        e.update(State::Downloading { got: 1, total: 10 });
        assert!(e.bar().is_none());
        e.update(State::Failed("x".into()));
        assert!(e.bar().is_none());
        e.update(State::Ready);
        let b = e.bar().unwrap();
        assert_eq!(b.action, "다시 시작");
        assert_eq!(e.action(), Some(EngineCmd::Restart));
    }

    #[test]
    fn each_state_has_its_button() {
        assert_eq!(ui(State::Downloading { got: 50_000_000, total: 100_000_000 }).bar().unwrap().action, "");
        assert_eq!(ui(State::Ready).bar().unwrap().action, "다시 시작");
        assert_eq!(ui(State::Failed("x".into())).bar().unwrap().action, "다시 받기");
        assert_eq!(ui(State::Verifying).bar().unwrap().percent, 101);
    }

    #[test]
    fn downloading_shows_percent_and_size() {
        let b = ui(State::Downloading { got: 52_000_000, total: 130_000_000 }).bar().unwrap();
        assert_eq!(b.percent, 40);
        assert!(b.text.contains("52 / 130MB"), "{}", b.text);
    }

    #[test]
    fn hidden_until_the_state_changes_kind() {
        let mut e = ui(State::Downloading { got: 1, total: 10 });
        e.hidden = true;
        e.update(State::Downloading { got: 5, total: 10 });
        assert!(e.bar().is_none());
        e.update(State::Ready);
        assert!(e.bar().is_some());
    }
}
