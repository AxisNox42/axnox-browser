use axnox_browser::split::*;

fn area() -> Rect {
    Rect { x: 0., y: 0., w: 1006., h: 600. }
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[test]
fn split_makes_group_half_half() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    let r = pane_rects(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(
        r,
        vec![(1, Rect { x: 0., y: 0., w: 500., h: 600. }), (2, Rect { x: 506., y: 0., w: 500., h: 600. })]
    );
    assert_eq!(b.group_of(2).unwrap().id, g);
}

#[test]
fn simple_mode_refuses_third() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    assert!(matches!(b.split(2, 3, Side::Bottom, SplitMode::Simple), Err(SplitErr::Full)));
    assert!(b.split(2, 3, Side::Bottom, SplitMode::Tile).is_ok());
    assert_eq!(b.members(b.group_of(1).unwrap().id), vec![1, 2, 3]);
}

#[test]
fn tile_mode_caps_at_six() {
    let mut b = Board::default();
    for n in 2..=6 {
        b.split(n - 1, n, Side::Right, SplitMode::Tile).unwrap();
    }
    assert!(matches!(b.split(6, 7, Side::Right, SplitMode::Tile), Err(SplitErr::Full)));
    assert_eq!(b.members(b.group_of(1).unwrap().id).len(), MAX_PANES);
}

#[test]
fn left_side_puts_new_first() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Left, SplitMode::Simple).unwrap();
    assert_eq!(b.members(g), vec![2, 1]);
    let g = b.split(3, 4, Side::Top, SplitMode::Simple).unwrap();
    assert_eq!(b.members(g), vec![4, 3]);
}

#[test]
fn split_moves_new_tab_out_of_its_old_group() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    b.split(3, 2, Side::Right, SplitMode::Simple).unwrap();
    assert!(b.group_of(1).is_none());
    assert_eq!(b.members(b.group_of(3).unwrap().id), vec![3, 2]);
}

#[test]
fn remove_collapses() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    assert_eq!(b.remove(2), Some(g));
    assert_eq!(b.members(g), vec![1, 3]);
    let r = pane_rects(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(r[1].1, Rect { x: 506., y: 0., w: 500., h: 600. });
    assert_eq!(b.remove(3), None);
    assert!(b.group_of(1).is_none());
}

#[test]
fn remove_focus_moves_to_sibling() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    b.set_focus(2);
    b.remove(2);
    assert_eq!(b.group_of(1).unwrap().focus, 3);
}

#[test]
fn ungroup_returns_members() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    assert_eq!(b.ungroup(g), vec![1, 2]);
    assert!(b.group_of(1).is_none() && b.group_of(2).is_none());
}

#[test]
fn set_ratio_clamps_to_min_pane() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    b.set_ratio(g, &[], 50., area(), GAP);
    let r = pane_rects(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(r[0].1.w, MIN_PANE.0);
    b.set_ratio(g, &[], 990., area(), GAP);
    let r = pane_rects(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(r[1].1.w, MIN_PANE.0);
    b.set_ratio(g, &[], 306., area(), GAP);
    let r = pane_rects(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(r[0].1.w, 306.);
}

#[test]
fn tiny_area_no_overlap() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    let a = Rect { x: 10., y: 20., w: 300., h: 100. };
    let r = pane_rects(&b.group_of(1).unwrap().root, a, GAP);
    assert_eq!(r.len(), 3);
    for (i, (_, p)) in r.iter().enumerate() {
        assert!(p.w >= 1. && p.h >= 1., "{p:?}");
        assert!(p.x >= a.x && p.y >= a.y && p.x + p.w <= a.x + a.w && p.y + p.h <= a.y + a.h, "{p:?}");
        for (_, q) in &r[i + 1..] {
            assert!(!overlaps(p, q), "{p:?} {q:?}");
        }
    }
}

#[test]
fn dividers_match_gaps() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    let d = dividers(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].rect, Rect { x: 500., y: 0., w: 6., h: 600. });
    assert_eq!(d[0].dir, Dir::Row);
    assert!(d[0].path.is_empty());
}

#[test]
fn nested_divider_path() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    let d = dividers(&b.group_of(1).unwrap().root, area(), GAP);
    assert_eq!(d.len(), 2);
    assert_eq!(d[1].path, vec![true]);
    assert_eq!(d[1].dir, Dir::Col);
    assert_eq!(d[1].rect, Rect { x: 506., y: 297., w: 500., h: 6. });
}

#[test]
fn replace_keeps_shape() {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    assert!(b.replace(2, 9));
    assert_eq!(b.members(g), vec![1, 9]);
    assert!(!b.replace(42, 43));
}

#[test]
fn same_tab_refused() {
    let mut b = Board::default();
    assert!(matches!(b.split(1, 1, Side::Right, SplitMode::Simple), Err(SplitErr::Same)));
}

#[test]
fn mode_from_key() {
    assert_eq!(SplitMode::from_key("tile"), SplitMode::Tile);
    assert_eq!(SplitMode::from_key("float"), SplitMode::Float);
    assert_eq!(SplitMode::from_key("??"), SplitMode::Simple);
    assert_eq!(SplitMode::Simple.max_panes(), 2);
}

#[test]
fn float_removes_from_group() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    b.float(2, Rect { x: 10., y: 10., w: 300., h: 200. }, false);
    assert!(b.group_of(1).is_none());
    assert_eq!(b.floats().len(), 1);
    assert_eq!(b.float_of(2).unwrap().rect.w, 300.);
    assert!(b.unfloat(2).is_some());
    assert!(b.floats().is_empty());
}

#[test]
fn split_takes_tab_out_of_float() {
    let mut b = Board::default();
    b.float(2, Rect::default(), false);
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    assert!(b.float_of(2).is_none());
}

#[test]
fn visible_includes_group_and_floats() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    b.float(5, Rect::default(), false);
    b.float(1, Rect::default(), true);
    assert_eq!(b.visible(Some(2)), vec![2, 5, 1]);
    assert_eq!(b.visible(Some(9)), vec![9, 5, 1]);
    assert_eq!(b.visible(None), vec![5, 1]);
    b.split(3, 4, Side::Right, SplitMode::Simple).unwrap();
    assert_eq!(b.visible(Some(4)), vec![3, 4, 5, 1]);
}

#[test]
fn clamp_after_shrink() {
    let r = Rect { x: 700., y: 500., w: 400., h: 300. };
    assert_eq!(clamp_inside(r, Rect { x: 0., y: 0., w: 800., h: 600. }), Rect { x: 400., y: 300., w: 400., h: 300. });
    assert_eq!(clamp_inside(r, Rect { x: 0., y: 0., w: 300., h: 200. }), Rect { x: 0., y: 0., w: 300., h: 200. });
    let r = Rect { x: -50., y: 20., w: 100., h: 100. };
    assert_eq!(clamp_inside(r, Rect { x: 10., y: 10., w: 800., h: 600. }), Rect { x: 10., y: 20., w: 100., h: 100. });
}

#[test]
fn raise_moves_last() {
    let mut b = Board::default();
    b.float(1, Rect::default(), false);
    b.float(2, Rect::default(), false);
    b.raise(1);
    assert_eq!(b.floats().iter().map(|f| f.tab).collect::<Vec<_>>(), vec![2, 1]);
}

fn ids(i: usize) -> Option<u64> {
    Some(i as u64 + 1)
}

#[test]
fn session_roundtrip() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    let g = b.group_of(1).unwrap().id;
    b.set_ratio(g, &[], 400., area(), GAP);
    b.set_focus(3);
    b.float(4, Rect { x: 1., y: 2., w: 300., h: 200. }, false);
    b.float(5, Rect { x: 9., y: 9., w: 480., h: 270. }, true);
    let (groups, floats) = b.to_session(&|t| Some(t as usize - 1));
    assert_eq!(floats.len(), 1);
    let back = Board::from_session(&groups, &floats, &ids);
    let g2 = back.group_of(1).unwrap();
    assert_eq!(g2.root, b.group_of(1).unwrap().root);
    assert_eq!(g2.focus, 3);
    assert_eq!(back.float_of(4).unwrap().rect, Rect { x: 1., y: 2., w: 300., h: 200. });
    assert!(back.float_of(5).is_none());
}

#[test]
fn restore_drops_missing() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Tile).unwrap();
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    b.float(4, Rect::default(), false);
    let (groups, floats) = b.to_session(&|t| Some(t as usize - 1));
    let back = Board::from_session(&groups, &floats, &|i| if i == 1 { None } else { ids(i) });
    assert_eq!(back.members(back.group_of(1).unwrap().id), vec![1, 3]);
    let back = Board::from_session(&groups, &floats, &|i| if i == 1 || i == 2 { None } else { ids(i) });
    assert!(back.group_of(1).is_none());
    let back = Board::from_session(&groups, &floats, &|i| if i == 3 { None } else { ids(i) });
    assert!(back.floats().is_empty());
}

#[test]
fn unsaved_tabs_leave_group_out_of_session() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    let (groups, _) = b.to_session(&|t| if t == 2 { None } else { Some(0) });
    assert!(groups.is_empty());
}

#[test]
fn rows_collect_group_members() {
    let mut b = Board::default();
    b.split(2, 5, Side::Right, SplitMode::Simple).unwrap();
    let r = rows(&[1, 2, 3, 4, 5], &|t| b.group_of(t).map(|g| g.id));
    assert_eq!(r, vec![vec![1], vec![2, 5], vec![3], vec![4]]);
}

#[test]
fn drop_zone_edges() {
    let p = Rect { x: 0., y: 0., w: 400., h: 400. };
    assert_eq!(drop_zone(p, 10., 200.), Some(Side::Left));
    assert_eq!(drop_zone(p, 390., 200.), Some(Side::Right));
    assert_eq!(drop_zone(p, 200., 10.), Some(Side::Top));
    assert_eq!(drop_zone(p, 200., 390.), Some(Side::Bottom));
    assert_eq!(drop_zone(p, 200., 200.), None);
    // corner: the nearer edge wins, a tie goes to left/right
    assert_eq!(drop_zone(p, 10., 20.), Some(Side::Left));
    assert_eq!(drop_zone(p, 20., 10.), Some(Side::Top));
    assert_eq!(drop_zone(p, 10., 10.), Some(Side::Left));
    // offset pane
    let q = Rect { x: 506., y: 0., w: 500., h: 600. };
    assert_eq!(drop_zone(q, 520., 300.), Some(Side::Left));
}

#[test]
fn zone_rect_halves() {
    let p = Rect { x: 100., y: 0., w: 400., h: 300. };
    assert_eq!(zone_rect(p, Some(Side::Right)), Rect { x: 300., y: 0., w: 200., h: 300. });
    assert_eq!(zone_rect(p, Some(Side::Top)), Rect { x: 100., y: 0., w: 400., h: 150. });
    assert_eq!(zone_rect(p, None), p);
}

#[test]
fn replace_unfloats_new() {
    let mut b = Board::default();
    b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    b.float(3, Rect { x: 0., y: 0., w: 300., h: 200. }, false);
    assert!(b.replace(2, 3));
    assert!(b.float_of(3).is_none());
}

#[test]
fn fit_float_keeps_min_size() {
    use axnox_browser::split::fit_float;
    let area = Rect { x: 0., y: 0., w: 1000., h: 600. };
    // fits: pushed inside
    assert_eq!(fit_float(Rect { x: 900., y: 0., w: 300., h: 200. }, area, 200., 120.), Rect { x: 700., y: 0., w: 300., h: 200. });
    // smaller than the window minimum: not shrunk below it
    let narrow = Rect { x: 0., y: 0., w: 150., h: 600. };
    let r = fit_float(Rect { x: 0., y: 0., w: 300., h: 200. }, narrow, 200., 120.);
    assert!(r.w >= 200. && r.h >= 120.);
}
