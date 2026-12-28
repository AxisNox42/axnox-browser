use lepton::menus::*;

#[test]
fn saved_tabs_can_be_taken_out_and_deleted() {
    let m = tab_menu(TabState { saved: true, ..Default::default() }, false);
    assert_eq!(m[0].cmd, TabCmd::Save(false));
    assert!(m.iter().any(|e| e.cmd == TabCmd::Delete));
    let m = tab_menu(TabState::default(), false);
    assert_eq!(m[0].cmd, TabCmd::Save(true));
    assert!(!m.iter().any(|e| e.cmd == TabCmd::Delete || e.cmd == TabCmd::Ungroup));
}

#[test]
fn main_menu_follows_state() {
    let find = |compact, top| main_menu(compact, top, SiteOff::default(), false).iter().map(|e| e.label.as_str()).collect::<Vec<_>>().join("|");
    assert!(find(true, false).contains("컴팩트 모드 끄기"));
    assert!(find(false, true).contains("사이드바"));
    assert!(find(false, false).contains("새 창"));
    assert!(find(false, false).contains("새 시크릿 창"));
    assert!(find(false, false).contains("열린 탭 검색"));
    assert!(!find(false, false).contains("제스처"));
    // the same rows whatever these are
    let rows = |c, t, g| main_menu(c, t, SiteOff { gestures: Some(g), dark: None }, false).iter().map(|e| e.cmd).collect::<Vec<_>>();
    assert_eq!(rows(false, false, false), rows(true, true, true));
    assert!(rows(false, false, false).contains(&Cmd::SiteGestures));
    let tm = tab_menu(TabState { muted: true, ..Default::default() }, false);
    assert!(tm.iter().any(|e| e.cmd == TabCmd::Duplicate));
    assert!(tm.iter().any(|e| e.cmd == TabCmd::Mute(false)));
}

#[test]
fn dual_tab_is_offered_only_with_the_engine() {
    let has = |g| main_menu(false, false, SiteOff { gestures: g, dark: None }, false).iter().any(|e| e.cmd == Cmd::Dual);
    assert!(has(Some(false)) && !has(None));
    let tab = |dual| tab_menu(TabState { dual, ..Default::default() }, false).iter().any(|e| e.cmd == TabCmd::Dual);
    assert!(tab(true) && !tab(false));
}

#[test]
fn dark_recoloring_has_a_row_only_while_in_use() {
    let row = |dark| main_menu(false, false, SiteOff { gestures: Some(false), dark }, false).into_iter().find(|e| e.cmd == Cmd::SiteDark).map(|e| e.label);
    assert_eq!(row(None), None);
    assert!(row(Some(false)).unwrap().contains("않기"));
    assert!(row(Some(true)).unwrap().ends_with("바꾸기"));
}
