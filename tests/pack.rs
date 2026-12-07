use axnox_browser::layout::Layout;
use axnox_browser::pack::*;
use axnox_browser::theme::{Rgb, Theme};
use std::fs;

#[test]
fn no_dir_is_builtin() {
    let c = load_ui(None, false);
    assert_eq!(c.layout, Layout::default_layout());
    assert!(c.source.is_none());
}

#[test]
fn missing_dir_is_builtin() {
    let d = tempfile::tempdir().unwrap();
    let c = load_ui(Some(&d.path().join("nope")), false);
    assert!(c.source.is_none());
    assert!(c.warnings.is_empty());
}

#[test]
fn disabled_file_ignored() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("theme.json"), r##"{"bg":"#000000"}"##).unwrap();
    fs::write(d.path().join(".disabled"), "").unwrap();
    let c = load_ui(Some(d.path()), false);
    assert!(c.source.is_none());
    assert_eq!(c.theme, Theme::v2_default());
}

#[test]
fn safe_env_ignored() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("theme.json"), r##"{"bg":"#000000"}"##).unwrap();
    let c = load_ui(Some(d.path()), true);
    assert_eq!(c.theme, Theme::v2_default());
}

#[test]
fn only_theme_file_uses_builtin_layout() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("theme.json"), r##"{"bg":"#000000"}"##).unwrap();
    let c = load_ui(Some(d.path()), false);
    assert_eq!(c.theme.bg, Rgb(0, 0, 0));
    assert_eq!(c.layout, Layout::default_layout());
    assert_eq!(c.source.as_deref(), Some(d.path()));
}

#[test]
fn broken_layout_warns_and_keeps_theme() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("layout.json"), "{oops").unwrap();
    fs::write(d.path().join("theme.json"), r##"{"bg":"#000000"}"##).unwrap();
    let c = load_ui(Some(d.path()), false);
    assert_eq!(c.theme.bg, Rgb(0, 0, 0));
    assert_eq!(c.layout, Layout::default_layout());
    assert!(c.warnings.iter().any(|w| w.starts_with("layout.json: ")), "{:?}", c.warnings);
}
