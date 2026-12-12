//! What the main menu and a tab's context menu hold. The chrome only draws the list and
//! reports which row was picked.
use crate::keys::{label, Shortcut};

pub struct Entry<C> {
    pub cmd: C,
    pub label: &'static str,
    pub keys: String,
    /// A line above this entry.
    pub gap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    NewTab,
    Reopen,
    Downloads,
    Extensions,
    Find,
    DevTools,
    Compact,
    TabSide,
    Fullscreen,
    Help,
    News,
    Settings,
    PackDir,
    About,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabCmd {
    /// Save in the Space / take out of it.
    Save(bool),
    Right,
    Down,
    /// Float, or back into the browser.
    Float,
    Pip,
    Ungroup,
    Reload,
    /// Close (a Space tab goes to sleep).
    Close,
    /// Take a Space tab away for good.
    Delete,
}

fn entry<C>(cmd: C, label: &'static str, keys: String, gap: bool) -> Entry<C> {
    Entry { cmd, label, keys, gap }
}

pub fn main_menu(compact: bool, tabs_top: bool, mac: bool) -> Vec<Entry<Cmd>> {
    let k = |s| label(s, mac);
    // the page engine's own keys
    let find = if mac { "⌘F" } else { "Ctrl+F" };
    let dev = if mac { "" } else { "F12" };
    vec![
        entry(Cmd::NewTab, "새 탭", k(Shortcut::NewTab), false),
        entry(Cmd::Reopen, "닫은 탭 다시 열기", k(Shortcut::Reopen), false),
        entry(Cmd::Downloads, "다운로드", k(Shortcut::Downloads), true),
        entry(Cmd::Extensions, "확장 프로그램", String::new(), false),
        entry(Cmd::Find, "찾기", find.into(), false),
        entry(Cmd::DevTools, "개발자 도구", dev.into(), false),
        entry(Cmd::Compact, if compact { "컴팩트 모드 끄기" } else { "컴팩트 모드 (막대 숨기기)" }, k(Shortcut::Compact), true),
        entry(Cmd::TabSide, if tabs_top { "탭을 옆으로 (사이드바)" } else { "탭을 위로" }, String::new(), false),
        entry(Cmd::Fullscreen, "전체 화면", k(Shortcut::Fullscreen), false),
        entry(Cmd::Help, "사용 방법", k(Shortcut::Help), true),
        entry(Cmd::News, "업데이트 소식", String::new(), false),
        entry(Cmd::Settings, "설정", k(Shortcut::Settings), false),
        entry(Cmd::PackDir, "UI 팩 폴더 열기", String::new(), false),
        entry(Cmd::About, "Lepton 정보", String::new(), false),
        entry(Cmd::Quit, "종료", String::new(), false),
    ]
}

/// The state of the tab the menu is for.
#[derive(Debug, Clone, Copy, Default)]
pub struct TabState {
    pub saved: bool,
    pub grouped: bool,
    pub floating: bool,
}

pub fn tab_menu(t: TabState, mac: bool) -> Vec<Entry<TabCmd>> {
    let k = |s| label(s, mac);
    let mut v = vec![
        entry(TabCmd::Save(!t.saved), if t.saved { "Space에서 빼기" } else { "Space에 저장" }, String::new(), false),
        entry(TabCmd::Right, "오른쪽에 나란히", k(Shortcut::SplitRight), false),
        entry(TabCmd::Down, "아래에 나란히", k(Shortcut::SplitDown), false),
        entry(TabCmd::Float, if t.floating { "브라우저로 돌려놓기" } else { "떠 있는 창으로 보기" }, String::new(), false),
        entry(TabCmd::Pip, "PIP로 보기", k(Shortcut::Pip), false),
    ];
    if t.grouped {
        v.push(entry(TabCmd::Ungroup, "나누기 풀기", k(Shortcut::Ungroup), false));
    }
    v.push(entry(TabCmd::Reload, "새로 고침", String::new(), false));
    v.push(entry(TabCmd::Close, if t.saved { "잠재우기" } else { "탭 닫기" }, k(Shortcut::CloseTab), false));
    if t.saved {
        v.push(entry(TabCmd::Delete, "Space에서 삭제", String::new(), false));
    }
    v
}
