//! Command palette (`Ctrl+K`): merges app commands, open/sleeping tabs, and history into one list.

use crate::bookmarks::Bookmark;
use crate::history::Suggestion;
use crate::keys::{self, Shortcut};
use crate::tabs::{Tab, TabState};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub keywords: &'static str,
    pub shortcut: Option<Shortcut>,
}

/// Built-in commands exposed in the palette. Order defines the default empty-query ranking.
pub const COMMANDS: &[Command] = &[
    Command { id: "new-tab", title: "새 탭 열기", keywords: "new tab open", shortcut: Some(Shortcut::NewTab) },
    Command { id: "bookmark", title: "이 페이지 북마크 추가/해제", keywords: "bookmark star save favorite", shortcut: Some(Shortcut::Bookmark) },
    Command { id: "reader-mode", title: "읽기 모드 전환", keywords: "reader reading article clean mode", shortcut: None },
    Command { id: "translate-page", title: "이 페이지 한국어로 번역", keywords: "translate korean google page 번역", shortcut: None },
    Command { id: "send-video", title: "AxNox Video로 보내기", keywords: "video youtube download axnox 영상 받기", shortcut: None },
    Command { id: "ask-agent", title: "AxNox Agent에 물어보기", keywords: "agent ai summarize ask axnox 요약 질문", shortcut: None },
    Command { id: "compact", title: "컴팩트 모드 전환", keywords: "compact sidebar toggle autohide", shortcut: Some(Shortcut::Compact) },
    Command { id: "mute-tab", title: "현재 탭 음소거 전환", keywords: "mute audio sound toggle", shortcut: Some(Shortcut::MuteTab) },
    Command { id: "split-right", title: "오른쪽으로 화면 나누기", keywords: "split right vertical pane", shortcut: Some(Shortcut::SplitRight) },
    Command { id: "split-down", title: "아래로 화면 나누기", keywords: "split down horizontal pane", shortcut: Some(Shortcut::SplitDown) },
    Command { id: "ungroup", title: "화면 분할 해제", keywords: "unsplit ungroup merge pane", shortcut: Some(Shortcut::Ungroup) },
    Command { id: "pip", title: "떠 있는 창 (PiP)", keywords: "pip float picture video", shortcut: Some(Shortcut::Pip) },
    Command { id: "reopen", title: "닫은 탭 다시 열기", keywords: "reopen restore closed tab", shortcut: Some(Shortcut::Reopen) },
    Command { id: "close-tab", title: "현재 탭 닫기", keywords: "close tab", shortcut: Some(Shortcut::CloseTab) },
    Command { id: "new-window", title: "새 창 열기", keywords: "new window", shortcut: Some(Shortcut::NewWindow) },
    Command { id: "new-private-window", title: "시크릿 창 열기", keywords: "private incognito window", shortcut: Some(Shortcut::NewPrivateWindow) },
    Command { id: "fullscreen", title: "전체 화면 전환", keywords: "fullscreen full screen", shortcut: Some(Shortcut::Fullscreen) },
    Command { id: "downloads", title: "다운로드 열기", keywords: "downloads", shortcut: Some(Shortcut::Downloads) },
    Command { id: "history", title: "방문 기록 열기", keywords: "history", shortcut: Some(Shortcut::History) },
    Command { id: "extensions", title: "확장 프로그램 열기", keywords: "extensions addons", shortcut: None },
    Command { id: "settings", title: "설정 열기", keywords: "settings preferences options", shortcut: Some(Shortcut::Settings) },
    Command { id: "help", title: "도움말 열기", keywords: "help docs", shortcut: Some(Shortcut::Help) },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Action token passed back when the row is activated (`cmd:<id>`, `tab:<id>`, or `url:<url>`).
    pub action: String,
    pub title: String,
    /// Secondary text (URL for tabs/history, empty for commands).
    pub subtitle: String,
    /// Right-aligned hint (shortcut key or `"탭"` / `"잠든 탭"` / `"기록"`).
    pub hint: String,
    /// URL to look up a site favicon for, if any.
    pub icon_url: String,
    /// Badge glyph when there is no favicon.
    pub badge: String,
}

fn match_text(q: &str, text: &str) -> bool {
    text.to_lowercase().contains(q)
}

fn cmd_item(c: &Command, mac: bool) -> Item {
    let hint = c.shortcut.map(|s| keys::label(s, mac)).unwrap_or_default();
    Item {
        action: format!("cmd:{}", c.id),
        title: c.title.to_string(),
        subtitle: String::new(),
        hint,
        icon_url: String::new(),
        badge: ">".to_string(),
    }
}

fn tab_item(t: &Tab) -> Item {
    let title = if t.title.is_empty() { t.url.clone() } else { t.title.clone() };
    let hint = match t.state {
        TabState::Live => "탭",
        TabState::Frozen | TabState::Discarded => "잠든 탭",
    };
    Item {
        action: format!("tab:{}", t.id),
        title,
        subtitle: t.url.clone(),
        hint: hint.to_string(),
        icon_url: t.url.clone(),
        badge: String::new(),
    }
}

fn bookmark_item(b: &Bookmark) -> Item {
    let title = if b.title.is_empty() { b.url.clone() } else { b.title.clone() };
    Item {
        action: format!("url:{}", b.url),
        title,
        subtitle: b.url.clone(),
        hint: "북마크".to_string(),
        icon_url: b.url.clone(),
        badge: "★".to_string(),
    }
}

fn history_item(s: &Suggestion) -> Item {
    let title = if s.title.is_empty() { s.url.clone() } else { s.title.clone() };
    Item {
        action: format!("url:{}", s.url),
        title,
        subtitle: s.url.clone(),
        hint: "기록".to_string(),
        icon_url: s.url.clone(),
        badge: String::new(),
    }
}

/// Builds the command palette rows for `raw_query`.
///
/// - Empty query: up to 4 tabs, then top commands up to `limit`.
/// - Query starting with `>`: commands only.
/// - Otherwise: matching commands, then tabs, then bookmarks, then history (deduplicated by URL).
pub fn query(raw_query: &str, tabs: &[Tab], bookmarks: &[Bookmark], history: &[Suggestion], limit: usize, mac: bool) -> Vec<Item> {
    if limit == 0 {
        return Vec::new();
    }
    let trimmed = raw_query.trim();
    let mut out = Vec::with_capacity(limit);

    if trimmed.is_empty() {
        for t in tabs.iter().take(4.min(limit)) {
            out.push(tab_item(t));
        }
        for c in COMMANDS {
            if out.len() >= limit {
                break;
            }
            out.push(cmd_item(c, mac));
        }
        return out;
    }

    if let Some(cmd_q) = trimmed.strip_prefix('>') {
        let q = cmd_q.trim().to_lowercase();
        for c in COMMANDS {
            if out.len() >= limit {
                break;
            }
            if q.is_empty() || match_text(&q, c.title) || match_text(&q, c.keywords) || match_text(&q, c.id) {
                out.push(cmd_item(c, mac));
            }
        }
        return out;
    }

    let q = trimmed.to_lowercase();
    for c in COMMANDS {
        if out.len() >= limit {
            return out;
        }
        if match_text(&q, c.title) || match_text(&q, c.keywords) || match_text(&q, c.id) {
            out.push(cmd_item(c, mac));
        }
    }

    let mut seen_urls: HashSet<&str> = HashSet::new();
    for t in tabs {
        if out.len() >= limit {
            return out;
        }
        if match_text(&q, &t.title) || match_text(&q, &t.url) {
            seen_urls.insert(t.url.as_str());
            out.push(tab_item(t));
        }
    }

    for b in bookmarks {
        if out.len() >= limit {
            return out;
        }
        if seen_urls.contains(b.url.as_str()) {
            continue;
        }
        if match_text(&q, &b.title) || match_text(&q, &b.url) {
            seen_urls.insert(b.url.as_str());
            out.push(bookmark_item(b));
        }
    }

    for s in history {
        if out.len() >= limit {
            break;
        }
        if seen_urls.contains(s.url.as_str()) {
            continue;
        }
        if match_text(&q, &s.title) || match_text(&q, &s.url) {
            out.push(history_item(s));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, title: &str, url: &str, state: TabState) -> Tab {
        Tab {
            id,
            url: url.into(),
            title: title.into(),
            pinned: false,
            folder: None,
            state,
            audible: false,
            muted: false,
            form_dirty: false,
            downloading: false,
            hidden_since: None,
        }
    }

    fn hist(title: &str, url: &str) -> Suggestion {
        Suggestion { title: title.into(), url: url.into() }
    }

    #[test]
    fn empty_query_shows_tabs_then_commands() {
        let tabs = vec![
            tab(1, "One", "https://one.test", TabState::Live),
            tab(2, "Two", "https://two.test", TabState::Frozen),
        ];
        let items = query("", &tabs, &[], &[], 5, false);
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].action, "tab:1");
        assert_eq!(items[0].hint, "탭");
        assert_eq!(items[1].action, "tab:2");
        assert_eq!(items[1].hint, "잠든 탭");
        assert_eq!(items[2].action, "cmd:new-tab");
        assert_eq!(items[2].hint, "Ctrl+T");
    }

    #[test]
    fn prefix_gt_filters_commands_only() {
        let tabs = vec![tab(1, "Split guide", "https://split.test", TabState::Live)];
        let h = vec![hist("Split history", "https://split-h.test")];
        let items = query(">split", &tabs, &[], &h, 10, false);
        assert!(!items.is_empty());
        assert!(items.iter().all(|i| i.action.starts_with("cmd:")));
        assert!(items.iter().any(|i| i.action == "cmd:split-right"));
    }

    #[test]
    fn korean_query_matches_command_and_dedups_history() {
        let tabs = vec![tab(9, "유튜브", "https://youtube.com", TabState::Live)];
        let h = vec![
            hist("유튜브", "https://youtube.com"),
            hist("유튜브 뮤직", "https://music.youtube.com"),
        ];
        let bms = vec![Bookmark { url: "https://music.youtube.com".into(), title: "유튜브 뮤직".into(), added_at: 1 }];
        let mute = query("음소거", &tabs, &bms, &h, 5, false);
        assert_eq!(mute[0].action, "cmd:mute-tab");
        assert_eq!(mute[0].hint, "Ctrl+M");

        let yt = query("유튜브", &tabs, &bms, &h, 10, false);
        assert_eq!(yt.len(), 2);
        assert_eq!(yt[0].action, "tab:9");
        assert_eq!(yt[1].action, "url:https://music.youtube.com");
        assert_eq!(yt[1].hint, "북마크");
        assert_eq!(yt[1].badge, "★");
    }

    #[test]
    fn gt_only_lists_commands() {
        let tabs = vec![tab(1, "Tab", "https://tab.test", TabState::Live)];
        let items = query(">", &tabs, &[], &[], 5, false);
        assert_eq!(items.len(), 5);
        assert!(items.iter().all(|i| i.action.starts_with("cmd:")));
    }
}
