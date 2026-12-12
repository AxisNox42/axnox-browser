//! The browser's shortcuts: one table for key handling, menu labels and the help pages.
//! Key codes are Windows virtual keys (the same numbers as JavaScript `keyCode`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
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
    SplitRight,
    SplitDown,
    Ungroup,
    Pip,
    /// The whole window, bars hidden.
    Fullscreen,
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
    b("split-right", Shortcut::SplitRight, MAIN_ALT, 0xDC),
    b("split-down", Shortcut::SplitDown, MAIN_ALT, 0xBD),
    b("ungroup", Shortcut::Ungroup, MAIN_ALT, b'U' as u32),
    b("pip", Shortcut::Pip, MAIN_ALT, b'P' as u32),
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

/// The shortcut for a key going down.
pub fn find(vk: u32, mods: Mods) -> Option<Shortcut> {
    BINDINGS.iter().find(|b| b.vk == vk && b.mods == mods).map(|b| b.shortcut)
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
    BINDINGS.iter().find(|b| b.on_mac() && b.vk == vk && b.mods == mods).map(|b| b.shortcut)
}

/// Mac: every combination that is a shortcut, for the page script that stops the page from
/// getting them first: key code and (cmd, ctrl, shift, alt).
pub fn mac_combos() -> Vec<(u32, [bool; 4])> {
    BINDINGS
        .iter()
        .filter(|b| b.on_mac())
        .map(|b| {
            let tab = b.vk == TAB;
            (b.vk, [b.mods.main && !tab, b.mods.main && tab, b.mods.shift, b.mods.alt])
        })
        .collect()
}

/// What menus show for a shortcut.
pub fn label(s: Shortcut, mac: bool) -> String {
    BINDINGS.iter().find(|b| b.shortcut == s).map(|b| b.label(mac)).unwrap_or_default()
}
