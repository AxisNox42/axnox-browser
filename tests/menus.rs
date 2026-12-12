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
    let find = |compact, top| main_menu(compact, top, false).iter().map(|e| e.label).collect::<Vec<_>>().join("|");
    assert!(find(true, false).contains("컴팩트 모드 끄기"));
    assert!(find(false, true).contains("사이드바"));
}
