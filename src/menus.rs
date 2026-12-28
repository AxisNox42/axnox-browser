//! What the main menu and a tab's context menu hold. The chrome only draws the list and
//! reports which row was picked.
use crate::keys::{label, Shortcut};

pub struct Entry<C> {
    pub cmd: C,
    pub label: String,
    pub keys: String,
    /// A line above this entry.
    pub gap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    NewTab,
    NewWindow,
    NewPrivateWindow,
    SearchTabs,
    /// This page on the left, the links clicked in it on the right.
    Dual,
    Reopen,
    Downloads,
    History,
    Extensions,
    Find,
    DevTools,
    Compact,
    TabSide,
    Fullscreen,
    /// Mouse gestures on this website: off, or on again.
    SiteGestures,
    /// Recoloring this website dark: off, or on again.
    SiteDark,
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
    /// Move into a Space folder, or take out of its folder (`None`).
    Folder(Option<u64>),
    /// Dual tab: links clicked in it open beside it.
    Dual,
    Right,
    Down,
    /// Float, or back into the browser.
    Float,
    Pip,
    Ungroup,
    Duplicate,
    Mute(bool),
    Reload,
    /// Close (a Space tab goes to sleep).
    Close,
    /// Take a Space tab away for good.
    Delete,
}

fn entry<C>(cmd: C, label: impl Into<String>, keys: String, gap: bool) -> Entry<C> {
    Entry { cmd, label: label.into(), keys, gap }
}

pub const DUAL: &str = "듀얼탭으로 보기";

pub fn site_gestures(off: bool) -> &'static str {
    if off { "이 사이트에서 마우스 제스처 켜기" } else { "이 사이트에서 마우스 제스처 끄기" }
}

pub fn site_dark(off: bool) -> &'static str {
    if off { "이 사이트도 어둡게 바꾸기" } else { "이 사이트는 어둡게 바꾸지 않기" }
}

/// What is turned off on the website on screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SiteOff {
    /// Mouse gestures (None: this version of the browser has none).
    pub gestures: Option<bool>,
    /// Recoloring light pages dark (None: not in use, or not a website).
    pub dark: Option<bool>,
}

pub fn main_menu(compact: bool, tabs_top: bool, site: SiteOff, mac: bool) -> Vec<Entry<Cmd>> {
    let k = |s| label(s, mac);
    // the page engine's own keys
    let find = if mac { "⌘F" } else { "Ctrl+F" };
    let dev = if mac { "" } else { "F12" };
    let mut v = vec![
        entry(Cmd::NewTab, "새 탭", k(Shortcut::NewTab), false),
        entry(Cmd::NewWindow, "새 창", k(Shortcut::NewWindow), false),
        entry(Cmd::NewPrivateWindow, "새 시크릿 창", k(Shortcut::NewPrivateWindow), false),
        entry(Cmd::SearchTabs, "열린 탭 검색", k(Shortcut::SearchTabs), false),
        entry(Cmd::Reopen, "닫은 탭 다시 열기", k(Shortcut::Reopen), false),
        entry(Cmd::Downloads, "다운로드", k(Shortcut::Downloads), true),
        entry(Cmd::History, "방문 기록", k(Shortcut::History), false),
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
        entry(Cmd::About, "Lutra 정보", String::new(), false),
        entry(Cmd::Quit, "종료", String::new(), false),
    ];
    if let Some(off) = site.gestures {
        // dual tab needs the same engine
        let at = v.iter().position(|e| e.cmd == Cmd::Reopen).unwrap_or(v.len());
        v.insert(at, entry(Cmd::Dual, DUAL, String::new(), false));
        let at = v.iter().position(|e| e.cmd == Cmd::Help).unwrap_or(v.len());
        v.insert(at, entry(Cmd::SiteGestures, site_gestures(off), String::new(), false));
    }
    if let Some(off) = site.dark {
        let at = v.iter().position(|e| e.cmd == Cmd::Help).unwrap_or(v.len());
        v.insert(at, entry(Cmd::SiteDark, site_dark(off), String::new(), false));
    }
    v
}

/// The state of the tab the menu is for.
#[derive(Debug, Clone, Copy, Default)]
pub struct TabState {
    pub saved: bool,
    pub grouped: bool,
    pub floating: bool,
    pub muted: bool,
    pub in_folder: bool,
    /// This version has dual tab.
    pub dual: bool,
}

pub fn tab_menu(t: TabState, mac: bool) -> Vec<Entry<TabCmd>> {
    tab_menu_with_folders(t, &[], mac)
}

pub fn tab_menu_with_folders(t: TabState, folders: &[(u64, String)], mac: bool) -> Vec<Entry<TabCmd>> {
    let k = |s| label(s, mac);
    let mut v = vec![
        entry(TabCmd::Save(!t.saved), if t.saved { "Space에서 빼기" } else { "Space에 저장" }, String::new(), false),
    ];
    if t.in_folder {
        v.push(entry(TabCmd::Folder(None), "폴더에서 빼기", String::new(), false));
    }
    for (fid, name) in folders {
        v.push(entry(TabCmd::Folder(Some(*fid)), format!("폴더로 이동: {name}"), String::new(), false));
    }
    if t.dual {
        v.push(entry(TabCmd::Dual, DUAL, String::new(), false));
    }
    v.extend([
        entry(TabCmd::Right, "오른쪽에 나란히", k(Shortcut::SplitRight), false),
        entry(TabCmd::Down, "아래에 나란히", k(Shortcut::SplitDown), false),
        entry(TabCmd::Float, if t.floating { "브라우저로 돌려놓기" } else { "떠 있는 창으로 보기" }, String::new(), false),
        entry(TabCmd::Pip, "PIP로 보기", k(Shortcut::Pip), false),
    ]);
    if t.grouped {
        v.push(entry(TabCmd::Ungroup, "나누기 풀기", k(Shortcut::Ungroup), false));
    }
    v.push(entry(TabCmd::Duplicate, "탭 복제", String::new(), false));
    v.push(entry(TabCmd::Mute(!t.muted), if t.muted { "음소거 해제" } else { "탭 음소거" }, k(Shortcut::MuteTab), false));
    v.push(entry(TabCmd::Reload, "새로 고침", String::new(), false));
    v.push(entry(TabCmd::Close, if t.saved { "잠재우기" } else { "탭 닫기" }, k(Shortcut::CloseTab), false));
    if t.saved {
        v.push(entry(TabCmd::Delete, "Space에서 삭제", String::new(), false));
    }
    v
}
