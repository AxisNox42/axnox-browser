use axnox_browser::store::*;
use std::fs;

#[test]
fn settings_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    let mut s = Settings::default();
    s.freeze_after_min = 9;
    s.search.name = "Naver".into();
    save_json(&p, &s).unwrap();
    let (back, w): (Settings, _) = load_json(&p);
    assert!(w.is_none());
    assert_eq!(back, s);
}

#[test]
fn defaults() {
    let s = Settings::default();
    assert_eq!(s.search.name, "Google");
    assert_eq!((s.freeze_after_min, s.discard_after_min), (2, 30));
    assert!(s.adblock && s.animations && !s.restore_session);
}

#[test]
fn missing_file_is_default_no_warning() {
    let d = tempfile::tempdir().unwrap();
    let (s, w): (Settings, _) = load_json(&d.path().join("nope.json"));
    assert_eq!(s, Settings::default());
    assert!(w.is_none());
}

#[test]
fn corrupt_file_backed_up() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    fs::write(&p, "{broken").unwrap();
    let (s, w): (Settings, _) = load_json(&p);
    assert_eq!(s, Settings::default());
    assert!(w.is_some());
    assert_eq!(fs::read_to_string(d.path().join("settings.json.bad")).unwrap(), "{broken");
}

#[test]
fn unknown_and_missing_fields() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    fs::write(&p, r#"{"freeze_after_min":7,"future_thing":true}"#).unwrap();
    let (s, w): (Settings, _) = load_json(&p);
    assert!(w.is_none());
    assert_eq!(s.freeze_after_min, 7);
    assert_eq!(s.discard_after_min, 30);
}

#[test]
fn newer_session_version_starts_empty() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("session.json");
    fs::write(&p, r#"{"version":99,"tabs":[{"url":"a","title":"","pinned":false}],"active":0}"#).unwrap();
    let (s, w) = load_session(&p);
    assert!(s.tabs.is_empty());
    assert!(w.is_some());
    assert!(d.path().join("session.json.bad").exists());
}

#[test]
fn session_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("session.json");
    let s = Session {
        version: SESSION_VERSION,
        tabs: vec![SessionTab { url: "https://a.com/".into(), title: "A".into(), pinned: true }],
        active: 0,
        ..Session::default()
    };
    save_json(&p, &s).unwrap();
    assert_eq!(load_session(&p).0, s);
}

#[test]
fn policy_converts_minutes() {
    let s = Settings::default();
    let p = s.policy();
    assert_eq!((p.freeze_after_s, p.discard_after_s), (120, 1800));
}

#[test]
fn policy_discard_never_before_freeze() {
    let mut s = Settings::default();
    s.freeze_after_min = 40;
    s.discard_after_min = 10;
    let p = s.policy();
    assert!(p.discard_after_s >= p.freeze_after_s);
}

#[test]
fn save_is_atomic() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    save_json(&p, &Settings::default()).unwrap();
    assert!(p.exists());
    assert!(!d.path().join("settings.json.tmp").exists());
}

#[test]
fn save_creates_parent_dir() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a").join("b.json");
    save_json(&p, &Settings::default()).unwrap();
    assert!(p.exists());
}

#[test]
fn old_files_stop_reopening_one_time_tabs_once() {
    let mut s: Settings = serde_json::from_str(r#"{"restore_session":true,"defaults_rev":1}"#).unwrap();
    assert!(s.upgrade());
    assert!(!s.restore_session);
    // turned back on afterwards: stays on
    s.restore_session = true;
    assert!(!s.upgrade());
    assert!(s.restore_session);
}

#[test]
fn old_files_follow_new_freeze_default_once() {
    // an old file with the old default moves to 2 minutes
    let mut s: Settings = serde_json::from_str(r#"{"freeze_after_min":5}"#).unwrap();
    assert_eq!(s.defaults_rev, 0);
    assert!(s.upgrade());
    assert_eq!((s.freeze_after_min, s.defaults_rev), (2, axnox_browser::store::DEFAULTS_REV));
    // a value the user picked stays
    let mut s: Settings = serde_json::from_str(r#"{"freeze_after_min":9}"#).unwrap();
    assert!(s.upgrade());
    assert_eq!(s.freeze_after_min, 9);
    // already upgraded: the user may set 5 again and keep it
    s.freeze_after_min = 5;
    assert!(!s.upgrade());
    assert_eq!(s.freeze_after_min, 5);
    // a new install is current
    assert!(!Settings::default().upgrade());
}

#[test]
fn old_session_loads_without_groups() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("session.json");
    fs::write(&p, r#"{"version":1,"tabs":[{"url":"https://a.com/","title":"A","pinned":true}],"active":0}"#).unwrap();
    let (s, w) = load_session(&p);
    assert!(w.is_none());
    assert_eq!(s.tabs.len(), 1);
    assert!(s.groups.is_empty() && s.floats.is_empty());
}

#[test]
fn settings_defaults_split() {
    let s = Settings::default();
    assert_eq!(s.split_mode, "simple");
    assert!(s.float_confine);
}

#[test]
fn split_settings_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    let mut s = Settings::default();
    s.split_mode = "float".into();
    s.float_confine = false;
    save_json(&p, &s).unwrap();
    let (back, _): (Settings, _) = load_json(&p);
    assert_eq!(back, s);
}

#[test]
fn new_page_settings_default_for_old_files() {
    // a 0.3.1 settings file: none of the 0.3.2 fields
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.json");
    fs::write(&p, r#"{"freeze_after_min":2,"defaults_rev":2}"#).unwrap();
    let (s, _): (Settings, _) = load_json(&p);
    assert_eq!((s.page_theme.as_str(), s.zoom, s.tracking.as_str()), ("dark", 100, "balanced"));
    assert!(s.save_history);
    // older users see the first-run page once too
    assert!(!s.welcome_done);
}
