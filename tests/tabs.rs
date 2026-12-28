use lepton::tabs::*;

fn p() -> Policy {
    Policy { freeze_after_s: 300, discard_after_s: 1800 }
}

/// Two tabs: the first hidden since t=0, the second active.
fn two() -> (Tabs, TabId, TabId) {
    let mut t = Tabs::new();
    let a = t.open("https://a.com/", false, 0);
    t.activate(a, 0);
    let b = t.open("https://b.com/", false, 0);
    t.activate(b, 0);
    (t, a, b)
}

#[test]
fn hidden_tab_freezes_after_300s() {
    let (mut t, a, _) = two();
    assert!(t.tick(299, &p()).is_empty());
    assert_eq!(t.tick(300, &p()), vec![Action::Freeze(a)]);
    assert_eq!(t.get(a).unwrap().state, TabState::Frozen);
}

#[test]
fn frozen_discards_after_1800s() {
    let (mut t, a, _) = two();
    t.tick(300, &p());
    assert!(t.tick(1799, &p()).is_empty());
    assert_eq!(t.tick(1800, &p()), vec![Action::Discard(a)]);
    assert_eq!(t.get(a).unwrap().state, TabState::Discarded);
}

#[test]
fn long_gap_goes_straight_to_discard() {
    let (mut t, a, _) = two();
    assert_eq!(t.tick(5000, &p()), vec![Action::Discard(a)]);
}

#[test]
fn active_never_frozen() {
    let (mut t, _, b) = two();
    let acts = t.tick(10_000, &p());
    assert!(!acts.iter().any(|x| matches!(x, Action::Freeze(i) | Action::Discard(i) if *i == b)));
}

#[test]
fn audible_never_frozen() {
    let (mut t, a, _) = two();
    t.get_mut(a).unwrap().audible = true;
    assert!(t.tick(10_000, &p()).is_empty());
}

#[test]
fn audio_stop_restarts_clock() {
    let (mut t, a, _) = two();
    t.get_mut(a).unwrap().audible = true;
    t.tick(1000, &p());
    t.set_audible(a, false, 1000);
    assert!(t.tick(1299, &p()).is_empty());
    assert_eq!(t.tick(1300, &p()), vec![Action::Freeze(a)]);
}

#[test]
fn saved_space_tabs_also_sleep_when_hidden() {
    let (mut t, a, _) = two();
    t.set_pinned(a, true);
    assert_eq!(t.tick(10_000, &p()), vec![Action::Discard(a)]);
}

#[test]
fn place_moves_across_the_divider() {
    let mut t = Tabs::new();
    let a = t.open("a", false, 0);
    let b = t.open("b", false, 0);
    let c = t.open("c", false, 0);
    t.place(c, 0, true);
    t.place(b, 5, true);
    let ids: Vec<_> = t.list().iter().map(|x| (x.id, x.pinned)).collect();
    assert_eq!(ids, vec![(c, true), (b, true), (a, false)]);
    // back below the divider, at the top of the one-time tabs
    t.place(c, 0, false);
    let ids: Vec<_> = t.list().iter().map(|x| (x.id, x.pinned)).collect();
    assert_eq!(ids, vec![(b, true), (c, false), (a, false)]);
}

#[test]
fn unload_keeps_the_saved_tab_without_its_page() {
    let (mut t, a, b) = two();
    t.set_pinned(b, true);
    assert_eq!(t.unload(b, 5), Some(Action::Discard(b)));
    assert_eq!(t.get(b).unwrap().state, TabState::Discarded);
    assert_eq!(t.unload(b, 6), None);
    assert_eq!(t.fallback(b), Some(a));
    assert_eq!(t.list().len(), 2);
    // waking it loads the page again
    assert_eq!(t.activate(b, 7), vec![Action::Restore(b)]);
}

#[test]
fn clear_temporary_closes_only_one_time_tabs() {
    let (mut t, a, b) = two();
    t.set_pinned(a, true);
    let c = t.open("c", false, 0);
    let mut gone = t.clear_temporary();
    gone.sort();
    assert_eq!(gone, vec![b, c]);
    assert_eq!(t.list().len(), 1);
    // the active tab (b) was closed
    assert_eq!(t.active(), None);
    // and can come back
    assert!(t.reopen_closed(1).is_some());
    assert_eq!(t.list().len(), 2);
}

#[test]
fn form_dirty_never_frozen_or_discarded() {
    let (mut t, a, _) = two();
    t.get_mut(a).unwrap().form_dirty = true;
    assert!(t.tick(10_000, &p()).is_empty());
}

#[test]
fn downloading_never_frozen_or_discarded_until_done() {
    let (mut t, a, _) = two();
    t.set_downloading(a, true, 0);
    assert!(t.tick(10_000, &p()).is_empty());
    // done: its idle clock starts over, so it doesn't vanish the same second
    t.set_downloading(a, false, 10_000);
    assert!(t.tick(10_001, &p()).is_empty());
    assert!(!t.tick(20_000, &p()).is_empty());
}

#[test]
fn activate_discarded_restores() {
    let (mut t, a, _) = two();
    t.tick(5000, &p());
    assert_eq!(t.activate(a, 5001), vec![Action::Restore(a)]);
    assert_eq!(t.get(a).unwrap().state, TabState::Live);
}

#[test]
fn activate_frozen_thaws() {
    let (mut t, a, _) = two();
    t.tick(300, &p());
    assert_eq!(t.activate(a, 301), vec![Action::Thaw(a)]);
}

#[test]
fn close_active_picks_right_then_left() {
    let mut t = Tabs::new();
    let a = t.open("a", false, 0);
    let b = t.open("b", false, 0);
    let c = t.open("c", false, 0);
    t.activate(b, 0);
    assert_eq!(t.close(b, 1), Some(c));
    assert_eq!(t.active(), Some(c));
    assert_eq!(t.close(c, 2), Some(a));
    assert_eq!(t.close(a, 3), None);
    assert!(t.list().is_empty());
}

#[test]
fn close_hidden_keeps_active() {
    let (mut t, a, b) = two();
    assert_eq!(t.close(a, 1), Some(b));
}

#[test]
fn open_after_active() {
    let mut t = Tabs::new();
    let a = t.open("a", false, 0);
    let _b = t.open("b", false, 0);
    t.activate(a, 0);
    let c = t.open("c", true, 0);
    assert_eq!(t.list().iter().map(|x| x.id).collect::<Vec<_>>()[1], c);
}

#[test]
fn reopen_closed_restores_url_and_position() {
    let mut t = Tabs::new();
    let _a = t.open("a", false, 0);
    let b = t.open("b", false, 0);
    let _c = t.open("c", false, 0);
    t.close(b, 1);
    let r = t.reopen_closed(2).unwrap();
    assert_eq!(t.list()[1].id, r);
    assert_eq!(t.list()[1].url, "b");
    assert_eq!(t.active(), Some(r));
    assert!(t.reopen_closed(3).is_none());
}

#[test]
fn pinned_moves_front() {
    let mut t = Tabs::new();
    let _a = t.open("a", false, 0);
    let b = t.open("b", false, 0);
    t.set_pinned(b, true);
    assert_eq!(t.list()[0].id, b);
    // unpinned tabs cannot be moved in front of pinned ones
    let c = t.open("c", false, 0);
    t.move_to(c, 0);
    assert_eq!(t.list()[0].id, b);
}

#[test]
fn move_to_reorders() {
    let mut t = Tabs::new();
    let a = t.open("a", false, 0);
    let _b = t.open("b", false, 0);
    let _c = t.open("c", false, 0);
    t.move_to(a, 2);
    assert_eq!(t.list()[2].id, a);
    t.move_to(a, 99);
    assert_eq!(t.list()[2].id, a);
}

#[test]
fn tick_is_idempotent() {
    let (mut t, _, _) = two();
    assert_eq!(t.tick(300, &p()).len(), 1);
    assert!(t.tick(300, &p()).is_empty());
}

#[test]
fn closed_list_capped() {
    let mut t = Tabs::new();
    for i in 0..30 {
        let id = t.open(&format!("u{i}"), false, 0);
        t.close(id, 0);
    }
    let mut n = 0;
    while t.reopen_closed(1).is_some() {
        n += 1;
    }
    assert_eq!(n, 25);
}

#[test]
fn tick_skips_floats() {
    let mut t = Tabs::new();
    let a = t.open("https://a.com/", false, 0);
    let b = t.open("https://b.com/", false, 0);
    let c = t.open("https://c.com/", false, 0);
    t.activate(a, 0);
    t.set_shown(&[a, c], 0);
    let acts = t.tick(600, &p());
    assert_eq!(acts, vec![Action::Freeze(b)]);
    let acts = t.tick(3600, &p());
    assert_eq!(acts, vec![Action::Discard(b)]);
    assert_eq!(t.get(c).unwrap().state, TabState::Live);
}

#[test]
fn set_shown_restarts_hidden_clock() {
    let mut t = Tabs::new();
    let a = t.open("https://a.com/", false, 0);
    let c = t.open("https://c.com/", false, 0);
    t.activate(a, 0);
    t.set_shown(&[a, c], 0);
    assert_eq!(t.get(c).unwrap().hidden_since, None);
    t.set_shown(&[a], 100);
    assert_eq!(t.get(c).unwrap().hidden_since, Some(100));
    // switching away from a tab that is still shown (a float) keeps its clock stopped
    t.set_shown(&[a, c], 200);
    t.activate(c, 300);
    assert_eq!(t.get(a).unwrap().hidden_since, None);
    t.set_shown(&[c], 400);
    assert_eq!(t.get(a).unwrap().hidden_since, Some(400));
}

#[test]
fn set_shown_wakes_sleeping_panes() {
    let mut t = Tabs::new();
    let a = t.open("https://a.com/", false, 0);
    let c = t.open_discarded("https://c.com/", "C", false, 0);
    t.activate(a, 0);
    assert_eq!(t.set_shown(&[a, c], 10), vec![Action::Restore(c)]);
    assert_eq!(t.get(c).unwrap().state, TabState::Live);
}

fn five() -> (Tabs, Vec<TabId>) {
    let mut t = Tabs::new();
    let ids = (0..5).map(|i| t.open(&format!("https://{i}.com/"), false, 0)).collect();
    (t, ids)
}

fn order(t: &Tabs) -> Vec<TabId> {
    t.list().iter().map(|x| x.id).collect()
}

#[test]
fn place_block_keeps_together() {
    let (mut t, v) = five();
    // tabs 2 and 3 form one row; drop that row at row 2 of the one-time section
    let key = |id: TabId| (id == v[1] || id == v[2]).then_some(7u64);
    t.place_block(&[v[1], v[2]], 2, false, &key);
    assert_eq!(order(&t), vec![v[0], v[3], v[1], v[2], v[4]]);
}

#[test]
fn place_block_counts_rows_not_tabs() {
    let (mut t, v) = five();
    // 0 and 1 are one row: moving 4 to row 1 puts it after both
    let key = |id: TabId| (id == v[0] || id == v[1]).then_some(7u64);
    t.place_block(&[v[4]], 1, false, &key);
    assert_eq!(order(&t), vec![v[0], v[1], v[4], v[2], v[3]]);
}

#[test]
fn place_block_respects_space_divider() {
    let (mut t, v) = five();
    let key = |_| None;
    t.place_block(&[v[3], v[4]], 0, true, &key);
    assert_eq!(order(&t), vec![v[3], v[4], v[0], v[1], v[2]]);
    assert!(t.get(v[3]).unwrap().pinned && t.get(v[4]).unwrap().pinned);
    t.place_block(&[v[4]], 99, false, &key);
    assert_eq!(order(&t), vec![v[3], v[0], v[1], v[2], v[4]]);
    assert!(!t.get(v[4]).unwrap().pinned);
}

#[test]
fn kept_tab_stays_awake_until_its_popup_closes() {
    let (mut t, a, _) = two();
    t.set_kept(&[a], 0);
    assert!(t.tick(9999, &p()).is_empty());
    t.set_kept(&[], 10_000);
    assert!(t.tick(10_299, &p()).is_empty());
    assert_eq!(t.tick(10_300, &p()), vec![Action::Freeze(a)]);
}

#[test]
fn multiple_windows_get_distinct_tab_ids() {
    let (mut a, mut b) = (Tabs::new(), Tabs::new());
    let id1 = a.open("https://a.test", false, 0);
    let id2 = b.open("https://b.test", false, 0);
    assert_ne!(id1, id2);
}

#[test]
fn folders_clear_keeps_tabs_in_space() {
    let mut t = Tabs::new();
    let a = t.open("https://a.test", false, 0);
    let b = t.open("https://b.test", false, 0);
    t.set_folder(a, Some(1));
    t.set_folder(b, Some(2));
    assert!(t.get(a).unwrap().pinned);
    t.clear_folder(1);
    assert_eq!(t.get(a).unwrap().folder, None);
    assert!(t.get(a).unwrap().pinned);
    assert_eq!(t.get(b).unwrap().folder, Some(2));
}

#[test]
fn memory_limit_takes_the_tab_unseen_longest() {
    let mut t = Tabs::new();
    let ids: Vec<_> = (0..4).map(|i| t.open("https://a.com/", false, i)).collect();
    // seen in the order 1, 0, 2, 3 (3 is on screen)
    for (k, i) in [1usize, 0, 2, 3].into_iter().enumerate() {
        t.activate(ids[i], 10 * (k as u64 + 1));
    }
    assert_eq!(t.idle_longest(100, 60), Some((80, ids[1])));
    assert_eq!(t.unload(ids[1], 100), Some(Action::Discard(ids[1])));
    assert_eq!(t.idle_longest(100, 60), Some((70, ids[0])));
    t.unload(ids[0], 100);
    // left the screen at 40: 60 s ago
    assert_eq!(t.idle_longest(99, 60), None);
    assert_eq!(t.idle_longest(100, 60), Some((60, ids[2])));
    t.unload(ids[2], 100);
    assert_eq!(t.idle_longest(10_000, 60), None);
}

#[test]
fn memory_limit_leaves_protected_tabs() {
    for protect in [
        (|t: &mut Tabs, a| t.set_audible(a, true, 0)) as fn(&mut Tabs, TabId),
        |t, a| t.set_form_dirty(a, true, 0),
        |t, a| t.set_downloading(a, true, 0),
        |t, a| t.set_kept(&[a], 0),
        |t, a| drop(t.set_shown(&[a], 0)),
    ] {
        let (mut t, a, _) = two();
        assert_eq!(t.idle_longest(500, 60), Some((500, a)));
        protect(&mut t, a);
        assert_eq!(t.idle_longest(500, 60), None);
    }
}

#[test]
fn memory_limit_takes_frozen_tabs_too() {
    let (mut t, a, _) = two();
    t.tick(300, &p());
    assert_eq!(t.idle_longest(300, 60), Some((300, a)));
}
