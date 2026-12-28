//! Mouse gestures: hold the right button on a page, draw one or two strokes, let go.
//! docs/Plans/2026-12-22_mouse-gesture_spec.md. The shapes and what they do follow Naver Whale.

use crate::keys::Shortcut;
use std::collections::BTreeMap;

/// How far (logical px) the pointer goes before a held right button is a gesture, not a click.
pub const START: f32 = 12.0;
/// The shortest stroke that counts (logical px).
pub const STROKE: f32 = 24.0;
/// How much longer than wide a move must be to have a direction (a slanted one has none yet).
const LEAN: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Back,
    Forward,
    Reload,
    /// The new-tab page, in this tab (there is no home page to set).
    Home,
    Top,
    Bottom,
    PageUp,
    PageDown,
    Duplicate,
    Dual,
    /// Maximized: back to the size before.
    Maximize,
    Minimize,
    Key(Shortcut),
}

/// A gesture being drawn (logical px, any origin).
#[derive(Debug, Clone)]
pub struct Drawing {
    from: (f32, f32),
    /// The last point a stroke was counted at.
    anchor: (f32, f32),
    started: bool,
    dirs: Vec<Dir>,
}

impl Drawing {
    pub fn new(x: f32, y: f32) -> Drawing {
        Drawing { from: (x, y), anchor: (x, y), started: false, dirs: vec![] }
    }

    /// The pointer moved. True once it is a gesture (it stays one, even back at the start).
    pub fn to(&mut self, x: f32, y: f32) -> bool {
        self.started |= (x - self.from.0).hypot(y - self.from.1) >= START;
        let (dx, dy) = (x - self.anchor.0, y - self.anchor.1);
        let (w, h) = (dx.abs(), dy.abs());
        let dir = if w >= h * LEAN {
            if dx < 0. { Dir::Left } else { Dir::Right }
        } else if h >= w * LEAN {
            if dy < 0. { Dir::Up } else { Dir::Down }
        } else {
            return self.started;
        };
        // going on the same way moves the anchor along, so a turn counts from where it turned
        if self.dirs.last() == Some(&dir) {
            self.anchor = (x, y);
        } else if w.max(h) >= STROKE {
            self.dirs.push(dir);
            self.anchor = (x, y);
        }
        self.started
    }

    pub fn started(&self) -> bool {
        self.started
    }

    pub fn dirs(&self) -> &[Dir] {
        &self.dirs
    }
}

/// Every shape, by the name it has in the settings file, and what it does unless the user says
/// otherwise: Whale's own defaults.
pub const SHAPES: &[(&str, &[Dir], Action)] = &[
    ("left", &[Dir::Left], Action::Back),
    ("right", &[Dir::Right], Action::Forward),
    ("up", &[Dir::Up], Action::Nothing),
    ("down", &[Dir::Down], Action::Nothing),
    ("left-right", &[Dir::Left, Dir::Right], Action::Home),
    ("right-left", &[Dir::Right, Dir::Left], Action::Home),
    ("up-down", &[Dir::Up, Dir::Down], Action::Reload),
    ("down-up", &[Dir::Down, Dir::Up], Action::Reload),
    ("up-left", &[Dir::Up, Dir::Left], Action::Key(Shortcut::NewWindow)),
    ("up-right", &[Dir::Up, Dir::Right], Action::Key(Shortcut::NewTab)),
    ("down-left", &[Dir::Down, Dir::Left], Action::Key(Shortcut::NewPrivateWindow)),
    ("down-right", &[Dir::Down, Dir::Right], Action::Key(Shortcut::CloseTab)),
    ("left-up", &[Dir::Left, Dir::Up], Action::Key(Shortcut::Fullscreen)),
    ("left-down", &[Dir::Left, Dir::Down], Action::Key(Shortcut::Reopen)),
    ("right-up", &[Dir::Right, Dir::Up], Action::Maximize),
    ("right-down", &[Dir::Right, Dir::Down], Action::Minimize),
];

/// Everything a shape can be set to: its name in the settings file, and on screen.
pub const ACTIONS: &[(&str, Action, &str)] = &[
    ("none", Action::Nothing, "없음"),
    ("back", Action::Back, "뒤로"),
    ("forward", Action::Forward, "앞으로"),
    ("reload", Action::Reload, "새로 고침"),
    ("home", Action::Home, "새 탭 화면으로"),
    ("top", Action::Top, "맨 위로"),
    ("bottom", Action::Bottom, "맨 아래로"),
    ("page-up", Action::PageUp, "한 화면 위로"),
    ("page-down", Action::PageDown, "한 화면 아래로"),
    ("new-tab", Action::Key(Shortcut::NewTab), "새 탭"),
    ("close-tab", Action::Key(Shortcut::CloseTab), "탭 닫기"),
    ("reopen", Action::Key(Shortcut::Reopen), "닫은 탭 다시 열기"),
    ("prev-tab", Action::Key(Shortcut::PrevTab), "이전 탭"),
    ("next-tab", Action::Key(Shortcut::NextTab), "다음 탭"),
    ("duplicate", Action::Duplicate, "탭 복제"),
    ("mute", Action::Key(Shortcut::MuteTab), "탭 음소거"),
    ("bookmark", Action::Key(Shortcut::Bookmark), "북마크"),
    ("dual-tab", Action::Dual, "듀얼탭으로 보기"),
    ("split-right", Action::Key(Shortcut::SplitRight), "오른쪽에 나누기"),
    ("new-window", Action::Key(Shortcut::NewWindow), "새 창"),
    ("private-window", Action::Key(Shortcut::NewPrivateWindow), "새 시크릿 창"),
    ("maximize", Action::Maximize, "창 최대화"),
    ("minimize", Action::Minimize, "창 최소화"),
    ("fullscreen", Action::Key(Shortcut::Fullscreen), "전체 화면"),
    ("compact", Action::Key(Shortcut::Compact), "컴팩트 모드"),
];

/// The user's own choices: shape name → action name. Names nobody knows (another version's)
/// count as not chosen.
pub type Choices = BTreeMap<String, String>;

/// What a shape does (None: nothing).
pub fn action(dirs: &[Dir], own: &Choices) -> Option<Action> {
    let (name, _, usual) = SHAPES.iter().find(|(_, d, _)| *d == dirs)?;
    let chosen = own.get(*name).and_then(|c| ACTIONS.iter().find(|(id, ..)| id == c)).map(|(_, a, _)| *a);
    Some(chosen.unwrap_or(*usual)).filter(|a| *a != Action::Nothing)
}

/// Shown while drawing and in settings.
pub fn label(a: Action) -> &'static str {
    ACTIONS.iter().find(|(_, x, _)| *x == a).map_or("", |(_, _, l)| l)
}

/// The action's name in the settings file.
pub fn id(a: Action) -> &'static str {
    ACTIONS.iter().find(|(_, x, _)| *x == a).map_or("none", |(id, ..)| id)
}

pub fn arrows(dirs: &[Dir]) -> String {
    dirs.iter()
        .map(|d| match d {
            Dir::Left => '←',
            Dir::Right => '→',
            Dir::Up => '↑',
            Dir::Down => '↓',
        })
        .collect()
}

/// The website of an address, as the "off here" list names it (None: not a website).
pub fn site(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let h = u.host_str()?;
    Some(h.strip_prefix("www.").unwrap_or(h).to_string())
}

/// The entry of the "off here" list that covers `site`: the site itself or one it is part of
/// (`example.com` covers `app.example.com`).
pub fn covering<'a>(list: &'a [String], site: &str) -> Option<&'a str> {
    list.iter().map(String::as_str).find(|e| {
        !e.is_empty() && site.strip_suffix(e).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}
