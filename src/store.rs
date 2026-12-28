//! Where Lutra keeps its files, settings and session, and safe JSON load/save.
use crate::omnibox::SearchEngine;
use crate::tabs::Policy;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Names inside the data folder.
pub mod files {
    pub const SETTINGS: &str = "settings.json";
    pub const SESSION: &str = "session.json";
    pub const DOWNLOADS: &str = "downloads.json";
    pub const BOOKMARKS: &str = "bookmarks.json";
    pub const HISTORY: &str = "history.sqlite";
    pub const FAVICONS: &str = "favicons";
    pub const LOG: &str = "browser.log";
    pub const ENGINE: &str = "WebView2";
    pub const EXTENSIONS: &str = "extensions.json";
    /// Unpacked extensions: `<id>/<version folder>`.
    pub const EXTENSION_DIR: &str = "extensions";
}

/// The built-in layouts (`Settings::tab_layout`).
pub const LAYOUT_SIDE: &str = "sidebar";
pub const LAYOUT_TOP: &str = "top";

/// `%APPDATA%` on Windows, `~/Library/Application Support` on macOS, `~/.config` elsewhere.
pub fn config_root() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    return std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
}

/// `%APPDATA%\Lutra` — settings, session, history.
pub fn data_dir() -> Option<PathBuf> {
    config_root().map(|r| r.join(crate::APP_NAME))
}

/// The app's folder under `parent` as it is now: the new name's, or the latest old name's while
/// that one has not been moved.
pub fn app_dir(parent: &Path) -> PathBuf {
    let new = parent.join(crate::APP_NAME);
    if new.exists() {
        return new;
    }
    crate::OLD_APP_NAMES.iter().map(|n| parent.join(n)).find(|d| d.is_dir()).unwrap_or(new)
}

/// Moves a data folder from the latest old app name to the new one, once: only when an old one
/// exists and the new one does not. Returns the folder to use: the new one, or the old one
/// when it could not be moved (another copy of the old app still holds its files).
pub fn move_old_dir(parent: &Path) -> PathBuf {
    let new = parent.join(crate::APP_NAME);
    let old = app_dir(parent);
    if old == new {
        return new;
    }
    match std::fs::rename(&old, &new) {
        Ok(()) => new,
        Err(_) => old,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub search: SearchEngine,
    pub freeze_after_min: u32,
    pub discard_after_min: u32,
    /// Above this (MB, all of Lutra) the tabs unseen longest are discarded sooner. 0: no limit.
    pub memory_limit_mb: u32,
    pub adblock: bool,
    pub animations: bool,
    /// Hold the right mouse button and draw (`lepton::gesture`).
    pub mouse_gestures: bool,
    /// Shapes the user set to something else than usual.
    pub gesture_actions: crate::gesture::Choices,
    /// Websites (hosts) where the right button is left to the page.
    pub gesture_off_sites: Vec<String>,
    /// Reopen one-time tabs (below the divider) at start. Saved Space tabs always come back.
    pub restore_session: bool,
    /// Built-in layout when no pack `layout.json`: `"sidebar"` (default) or `"top"`.
    pub tab_layout: String,
    /// Compact mode: bars hide until the mouse touches the window edge.
    pub compact: bool,
    /// Tab sidebar width chosen by dragging its edge (None: the layout's own size).
    pub sidebar_width: Option<u32>,
    /// Where downloads are saved (None: the Windows Downloads folder).
    pub download_dir: Option<String>,
    /// Ask where to save each download.
    pub download_ask: bool,
    /// Split view: `"simple"` (two panes), `"tile"` (split again and again), `"float"` (floating windows).
    pub split_mode: String,
    /// Keep floating windows inside the main window's page area.
    pub float_confine: bool,
    /// What pages see as `prefers-color-scheme`: `"dark"` (default), `"light"`, `"system"`.
    /// [`THEME_FORCE`]: dark, and pages without a dark look are recolored.
    pub page_theme: String,
    /// Websites (hosts) that are never recolored.
    pub dark_off_sites: Vec<String>,
    /// Zoom for every page, percent (Ctrl+wheel still changes one page).
    pub zoom: u32,
    /// WebView2 tracking prevention: `"none"`, `"basic"`, `"balanced"` (default), `"strict"`.
    pub tracking: String,
    /// Keep visited pages for address suggestions.
    pub save_history: bool,
    /// Built-in app icon: one of [`APP_ICONS`] (window, taskbar, shortcuts).
    pub app_icon: String,
    /// The first-run setup page (`axnox://welcome`) was finished or skipped.
    pub welcome_done: bool,
    /// The last version whose update news (`lutra://news`) was shown.
    pub news_seen: String,
    /// Which built-in defaults this file has seen (old files: 0). See [`Settings::upgrade`].
    #[serde(default)]
    pub defaults_rev: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            search: SearchEngine::default(),
            freeze_after_min: 2,
            discard_after_min: 30,
            memory_limit_mb: 300,
            adblock: true,
            animations: true,
            mouse_gestures: true,
            gesture_actions: Default::default(),
            gesture_off_sites: vec![],
            restore_session: false,
            tab_layout: LAYOUT_SIDE.into(),
            compact: false,
            sidebar_width: None,
            download_dir: None,
            download_ask: false,
            split_mode: "simple".into(),
            float_confine: true,
            page_theme: "dark".into(),
            dark_off_sites: vec![],
            zoom: 100,
            tracking: "balanced".into(),
            save_history: true,
            app_icon: APP_ICONS[0].into(),
            welcome_done: false,
            news_seen: String::new(),
            defaults_rev: DEFAULTS_REV,
        }
    }
}

/// Built-in app icons, in the order of the icon resources in the exe (Windows "Change Icon"
/// index) and of the settings page. The first is the default.
/// `Settings::page_theme`: light pages are made dark too.
pub const THEME_FORCE: &str = "force";

pub const APP_ICONS: [&str; 3] = ["paper", "dark", "light"];

/// The icon index for a settings value (unknown values: the default).
pub fn app_icon_index(name: &str) -> usize {
    APP_ICONS.iter().position(|n| *n == name).unwrap_or(0)
}

/// Bumped when a built-in default changes in a way old settings files should follow.
pub const DEFAULTS_REV: u32 = 3;

impl Settings {
    /// Moves an old settings file to new defaults it never changed. True if anything changed.
    /// rev 1 (0.2.0): hidden tabs freeze after 2 minutes instead of 5.
    /// rev 2 (0.2.0): one-time tabs (below the divider) are not reopened at start.
    /// rev 3 (1.6.0): the memory limit; none for those who chose to keep tabs longer than usual.
    pub fn upgrade(&mut self) -> bool {
        if self.defaults_rev >= DEFAULTS_REV {
            return false;
        }
        if self.defaults_rev < 1 && self.freeze_after_min == 5 {
            self.freeze_after_min = 2;
        }
        if self.defaults_rev < 2 {
            self.restore_session = false;
        }
        if self.defaults_rev < 3 && self.discard_after_min > 30 {
            self.memory_limit_mb = 0;
        }
        self.defaults_rev = DEFAULTS_REV;
        true
    }

    /// Whether to open the update news at start: after an update to `version` that has news
    /// (`has_news`). A new install sees the first-run page instead.
    pub fn news_due(&self, version: &str, has_news: bool) -> bool {
        self.welcome_done && has_news && self.news_seen != version
    }

    pub fn tabs_top(&self) -> bool {
        self.tab_layout == LAYOUT_TOP
    }

    pub fn policy(&self) -> Policy {
        let freeze = self.freeze_after_min.max(1) as u64 * 60;
        Policy { freeze_after_s: freeze, discard_after_s: (self.discard_after_min as u64 * 60).max(freeze) }
    }
}

pub const SESSION_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceFolder {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionTab {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub folder: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub version: u32,
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    /// Folders inside Space (id, name, open).
    #[serde(default)]
    pub folders: Vec<SpaceFolder>,
    /// Split groups (v2). Leaves are indexes into `tabs`.
    pub groups: Vec<SessionGroup>,
    /// Floating windows (v2; picture-in-picture is not saved).
    pub floats: Vec<SessionFloat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SessionNode {
    Leaf(usize),
    Split { row: bool, ratio: f32, a: Box<SessionNode>, b: Box<SessionNode> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionGroup {
    pub root: SessionNode,
    pub focus: usize,
    /// Dual tab (1.5.0).
    #[serde(default)]
    pub linked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionFloat {
    pub tab: usize,
    pub rect: [f32; 4],
}

impl Default for Session {
    fn default() -> Self {
        Session { version: SESSION_VERSION, tabs: vec![], active: 0, folders: vec![], groups: vec![], floats: vec![] }
    }
}

fn backup(path: &Path) {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    let _ = std::fs::copy(path, PathBuf::from(bad));
}

/// Reads JSON. Missing file → default, no warning. Unreadable → default, the file is
/// copied to `<name>.bad`, and a Korean warning is returned.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (T::default(), None),
        Err(e) => return (T::default(), Some(format!("{}을(를) 읽지 못했습니다: {e}", path.display()))),
    };
    match serde_json::from_str(&text) {
        Ok(v) => (v, None),
        Err(e) => {
            backup(path);
            (T::default(), Some(format!("{}이(가) 깨져 기본값으로 시작합니다(원본은 .bad): {e}", path.display())))
        }
    }
}

/// Like [`load_json`], and a session from a newer version is set aside the same way.
pub fn load_session(path: &Path) -> (Session, Option<String>) {
    let (s, w): (Session, _) = load_json(path);
    if s.version > SESSION_VERSION {
        backup(path);
        return (Session::default(), Some(format!("더 새 버전({})의 세션이라 빈 세션으로 시작합니다", s.version)));
    }
    (s, w)
}

/// Writes to `<name>.tmp` and renames it over the target, so a crash never leaves half a file.
pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| format!("저장할 내용을 만들지 못했습니다: {e}"))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}에 쓰지 못했습니다: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}을(를) 바꾸지 못했습니다: {e}", path.display()))
}
