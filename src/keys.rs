//! The browser's shortcuts: one table for key handling, menu labels and the help pages.
//! Key codes are Windows virtual keys (the same numbers as JavaScript `keyCode`).

use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    NewWindow,
    NewPrivateWindow,
    CloseTab,
    FocusAddress,
    NextTab,
    PrevTab,
    Reopen,
    TabAt(usize),
    LastTab,
    Settings,
    Compact,
    Downloads,
    History,
    SplitRight,
    SplitDown,
    Ungroup,
    Pip,
    /// The whole window, bars hidden.
    Fullscreen,
    /// 음소거 토글
    MuteTab,
    /// 열린 탭 검색
    SearchTabs,
    /// 명령 팔레트 (Ctrl+K)
    Palette,
    /// 북마크 추가/해제 (Ctrl+D)
    Bookmark,
    /// 사용 방법 (axnox://help)
    Help,
}

/// Held keys. `main`: Ctrl (Cmd on a Mac).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub main: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub shortcut: Shortcut,
    pub mods: Mods,
    pub vk: u32,
    /// Name in the pages' data (`app.js`).
    pub id: &'static str,
}

const NONE: Mods = Mods { main: false, shift: false, alt: false };
const MAIN: Mods = Mods { main: true, ..NONE };
const MAIN_SHIFT: Mods = Mods { shift: true, ..MAIN };
const MAIN_ALT: Mods = Mods { alt: true, ..MAIN };
const ALT: Mods = Mods { alt: true, ..NONE };
const TAB: u32 = 0x09;

const fn b(id: &'static str, shortcut: Shortcut, mods: Mods, vk: u32) -> Binding {
    Binding { shortcut, mods, vk, id }
}

/// The first binding of a shortcut is the one shown in menus.
pub const BINDINGS: &[Binding] = &[
    b("new-tab", Shortcut::NewTab, MAIN, b'T' as u32),
    b("new-window", Shortcut::NewWindow, MAIN, b'N' as u32),
    b("new-private-window", Shortcut::NewPrivateWindow, MAIN_SHIFT, b'N' as u32),
    b("close-tab", Shortcut::CloseTab, MAIN, b'W' as u32),
    b("address", Shortcut::FocusAddress, MAIN, b'L' as u32),
    b("address-2", Shortcut::FocusAddress, NONE, 0x75),
    b("address-3", Shortcut::FocusAddress, ALT, b'D' as u32),
    b("reopen", Shortcut::Reopen, MAIN_SHIFT, b'T' as u32),
    b("next-tab", Shortcut::NextTab, MAIN, TAB),
    b("prev-tab", Shortcut::PrevTab, MAIN_SHIFT, TAB),
    b("tab-1", Shortcut::TabAt(0), MAIN, 0x31),
    b("tab-2", Shortcut::TabAt(1), MAIN, 0x32),
    b("tab-3", Shortcut::TabAt(2), MAIN, 0x33),
    b("tab-4", Shortcut::TabAt(3), MAIN, 0x34),
    b("tab-5", Shortcut::TabAt(4), MAIN, 0x35),
    b("tab-6", Shortcut::TabAt(5), MAIN, 0x36),
    b("tab-7", Shortcut::TabAt(6), MAIN, 0x37),
    b("tab-8", Shortcut::TabAt(7), MAIN, 0x38),
    b("last-tab", Shortcut::LastTab, MAIN, 0x39),
    b("settings", Shortcut::Settings, MAIN, 0xBC),
    b("compact", Shortcut::Compact, MAIN_ALT, b'C' as u32),
    b("downloads", Shortcut::Downloads, MAIN, b'J' as u32),
    b("history", Shortcut::History, MAIN, b'H' as u32),
    b("split-right", Shortcut::SplitRight, MAIN_ALT, 0xDC),
    b("split-down", Shortcut::SplitDown, MAIN_ALT, 0xBD),
    b("ungroup", Shortcut::Ungroup, MAIN_ALT, b'U' as u32),
    b("pip", Shortcut::Pip, MAIN_ALT, b'P' as u32),
    b("mute-tab", Shortcut::MuteTab, MAIN, b'M' as u32),
    b("search-tabs", Shortcut::SearchTabs, MAIN_SHIFT, b'A' as u32),
    b("palette", Shortcut::Palette, MAIN, b'K' as u32),
    b("bookmark", Shortcut::Bookmark, MAIN, b'D' as u32),
    b("fullscreen", Shortcut::Fullscreen, NONE, 0x7A),
    b("help", Shortcut::Help, NONE, 0x70),
];

impl Binding {
    /// On a Mac, Option+letter types a character and tab switching stays on Ctrl.
    fn on_mac(&self) -> bool {
        self.mods != ALT
    }

    pub fn label(&self, mac: bool) -> String {
        let m = self.mods;
        let key = match self.vk {
            TAB => "Tab".to_string(),
            0x70..=0x7B => format!("F{}", self.vk - 0x6F),
            0xBC => ",".into(),
            0xBD => "-".into(),
            0xDC => "\\".into(),
            v => char::from_u32(v).map(String::from).unwrap_or_default(),
        };
        let mut s = String::new();
        if mac && self.vk != TAB {
            for (on, c) in [(m.alt, "⌥"), (m.shift, "⇧"), (m.main, "⌘")] {
                if on {
                    s.push_str(c);
                }
            }
        } else {
            for (on, c) in [(m.main, "Ctrl+"), (m.shift, "Shift+"), (m.alt, "Alt+")] {
                if on {
                    s.push_str(c);
                }
            }
        }
        s + &key
    }
}

static CUSTOM_KEYMAP: RwLock<Option<Vec<Binding>>> = RwLock::new(None);

/// Installs custom bindings parsed from `keymap.json` (None restores built-in defaults).
pub fn set_keymap(bindings: Option<Vec<Binding>>) {
    if let Ok(mut g) = CUSTOM_KEYMAP.write() {
        *g = bindings;
    }
}

fn with_bindings<R>(f: impl FnOnce(&[Binding]) -> R) -> R {
    if let Ok(g) = CUSTOM_KEYMAP.read() {
        if let Some(ref custom) = *g {
            return f(custom);
        }
    }
    f(BINDINGS)
}

/// Parses a combo like `"Ctrl+Shift+K"`, `"Alt+D"`, `"F1"`, `"Ctrl+,"`, `"Ctrl+\\"`.
pub fn parse_combo(s: &str) -> Option<(Mods, u32)> {
    let mut mods = Mods::default();
    let mut key_part = None;
    for raw in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match raw.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "meta" | "main" => mods.main = true,
            "shift" => mods.shift = true,
            "alt" | "option" => mods.alt = true,
            other => {
                if key_part.is_some() {
                    return None;
                }
                key_part = Some(other.to_string());
            }
        }
    }
    let k = key_part?;
    let vk = match k.as_str() {
        "tab" => TAB,
        "," | "comma" => 0xBC,
        "-" | "minus" => 0xBD,
        "\\" | "backslash" => 0xDC,
        s if s.starts_with('f') && s.len() >= 2 => {
            let n: u32 = s[1..].parse().ok()?;
            if (1..=12).contains(&n) { 0x6F + n } else { return None }
        }
        s if s.len() == 1 => {
            let b = s.as_bytes()[0].to_ascii_uppercase();
            if b.is_ascii_alphanumeric() { b as u32 } else { return None }
        }
        _ => return None,
    };
    Some((mods, vk))
}

/// Parses `keymap.json` (`{ "new-tab": "Ctrl+T", "mute-tab": "" }`). Empty string disables the
/// binding. Bad entries produce Korean warnings and leave the built-in binding intact.
pub fn parse_keymap(text: &str) -> (Vec<Binding>, Vec<String>) {
    let mut list: Vec<Binding> = BINDINGS.to_vec();
    let mut warnings = Vec::new();
    let map: std::collections::BTreeMap<String, String> = match serde_json::from_str(text) {
        Ok(m) => m,
        Err(e) => {
            warnings.push(format!("JSON 형식 오류: {e}"));
            return (list, warnings);
        }
    };
    for (id, combo) in map {
        let Some(pos) = list.iter().position(|b| b.id == id) else {
            warnings.push(format!("알 수 없는 단축키 이름 '{id}'"));
            continue;
        };
        if combo.trim().is_empty() {
            list.remove(pos);
            continue;
        }
        match parse_combo(&combo) {
            Some((mods, vk)) => {
                list[pos].mods = mods;
                list[pos].vk = vk;
            }
            None => warnings.push(format!("'{id}'의 키 조합 '{combo}'을(를) 이해하지 못했습니다")),
        }
    }
    (list, warnings)
}

/// The shortcut for a key going down.
pub fn find(vk: u32, mods: Mods) -> Option<Shortcut> {
    with_bindings(|bs| bs.iter().find(|b| b.vk == vk && b.mods == mods).map(|b| b.shortcut))
}

/// Mac: Cmd plays Ctrl's part, except that Ctrl+Tab stays Ctrl+Tab.
pub fn find_mac(vk: u32, cmd: bool, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    let main = if vk == TAB {
        if cmd {
            return None;
        }
        ctrl
    } else {
        if ctrl {
            return None;
        }
        cmd
    };
    let mods = Mods { main, shift, alt };
    with_bindings(|bs| bs.iter().find(|b| b.on_mac() && b.vk == vk && b.mods == mods).map(|b| b.shortcut))
}

/// Mac: every combination that is a shortcut, for the page script that stops the page from
/// getting them first: key code and (cmd, ctrl, shift, alt).
pub fn mac_combos() -> Vec<(u32, [bool; 4])> {
    with_bindings(|bs| {
        bs.iter()
            .filter(|b| b.on_mac())
            .map(|b| {
                let tab = b.vk == TAB;
                (b.vk, [b.mods.main && !tab, b.mods.main && tab, b.mods.shift, b.mods.alt])
            })
            .collect()
    })
}

/// What menus show for a shortcut.
pub fn label(s: Shortcut, mac: bool) -> String {
    with_bindings(|bs| bs.iter().find(|b| b.shortcut == s).map(|b| b.label(mac)).unwrap_or_default())
}
