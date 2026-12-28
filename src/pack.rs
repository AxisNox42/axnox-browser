//! UI packs: `layout.json` and `theme.json` in `%APPDATA%\AxNox\ui\browser\` win over the
//! built-in values, file by file. A `.disabled` file in the folder or `AXNOX_UI_SAFE` turns
//! the pack off. A broken file never stops the app: it falls back and reports a warning.
use crate::keys::{parse_keymap, Binding};
use crate::layout::{parse_layout, Layout};
use crate::theme::{parse_theme, Theme};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct UiConfig {
    pub layout: Layout,
    /// `layout` came from the pack's `layout.json` (else it is the built-in default).
    pub layout_from_pack: bool,
    pub theme: Theme,
    pub keymap: Option<Vec<Binding>>,
    /// Korean messages, each prefixed with the file name (`layout.json: ...`).
    pub warnings: Vec<String>,
    /// The pack folder that was used, if any file in it was read.
    pub source: Option<PathBuf>,
}

/// `%APPDATA%\AxNox\ui\browser` (macOS/Linux: the usual config folder).
pub fn pack_dir() -> Option<PathBuf> {
    crate::store::config_root().map(|r| r.join("AxNox").join("ui").join("browser"))
}

pub fn load_ui(dir: Option<&Path>, safe_env: bool) -> UiConfig {
    let mut cfg = UiConfig {
        layout: Layout::default_layout(),
        layout_from_pack: false,
        theme: Theme::v2_default(),
        keymap: None,
        warnings: Vec::new(),
        source: None,
    };
    let Some(dir) = dir else { return cfg };
    if safe_env || !dir.is_dir() || dir.join(".disabled").exists() {
        return cfg;
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("layout.json")) {
        let (l, w) = parse_layout(&text);
        cfg.layout = l;
        cfg.layout_from_pack = true;
        cfg.warnings.extend(w.into_iter().map(|m| format!("layout.json: {m}")));
        cfg.source = Some(dir.to_path_buf());
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("theme.json")) {
        let (t, w) = parse_theme(&text);
        cfg.theme = t;
        cfg.warnings.extend(w.into_iter().map(|m| format!("theme.json: {m}")));
        cfg.source = Some(dir.to_path_buf());
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("keymap.json")) {
        let (k, w) = parse_keymap(&text);
        cfg.keymap = Some(k);
        cfg.warnings.extend(w.into_iter().map(|m| format!("keymap.json: {m}")));
        cfg.source = Some(dir.to_path_buf());
    }
    cfg
}
