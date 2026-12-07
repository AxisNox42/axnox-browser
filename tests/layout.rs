use axnox_browser::layout::*;

#[test]
fn empty_is_default() {
    let (l, w) = parse_layout("{}");
    assert_eq!(l, Layout::default_layout());
    assert!(w.is_empty());
}

#[test]
fn spec_example_parses() {
    let (l, w) = parse_layout(r#"{"version":1,"top":{"size":40,"items":["back","forward","reload","address","menu"]},"left":{"size":240,"mode":"autohide","items":["tabs","spacer","panels"]}}"#);
    assert!(w.is_empty(), "{w:?}");
    let left = l.bar(Edge::Left).unwrap();
    assert_eq!(left.mode, BarMode::AutoHide);
    assert_eq!(left.items[0], Item::Tabs);
    assert_eq!(left.size, 240);
    assert_eq!(l.bar(Edge::Top).unwrap().items.len(), 5);
}

#[test]
fn unknown_item_dropped_with_warning() {
    let (l, w) = parse_layout(r#"{"top":{"size":40,"items":["tabs","rocket"]}}"#);
    assert_eq!(l.bar(Edge::Top).unwrap().items, vec![Item::Tabs]);
    assert_eq!(w.len(), 1);
}

#[test]
fn duplicate_tabs_keeps_first() {
    let (l, w) = parse_layout(r#"{"top":{"size":40,"items":["tabs"]},"left":{"size":200,"items":["tabs"]}}"#);
    assert!(l.bar(Edge::Left).unwrap().items.is_empty());
    assert_eq!(w.len(), 1);
}

#[test]
fn missing_tabs_inserted_top_front() {
    let (l, w) = parse_layout(r#"{"top":{"size":40,"items":["address"]}}"#);
    assert_eq!(l.bar(Edge::Top).unwrap().items[0], Item::Tabs);
    assert!(!w.is_empty());
}

#[test]
fn missing_tabs_no_top_creates_top() {
    let (l, _) = parse_layout(r#"{"left":{"size":200,"items":["address"]}}"#);
    assert_eq!(l.bar(Edge::Top).unwrap().items, vec![Item::Tabs]);
}

#[test]
fn size_clamped() {
    let (l, w) = parse_layout(r#"{"top":{"size":5000,"items":["tabs"]}}"#);
    assert_eq!(l.bar(Edge::Top).unwrap().size, 600);
    assert_eq!(w.len(), 1);
}

#[test]
fn bad_json_is_default_with_warning() {
    let (l, w) = parse_layout("{oops");
    assert_eq!(l, Layout::default_layout());
    assert_eq!(w.len(), 1);
}

#[test]
fn newer_version_still_reads_known_fields() {
    let (l, w) = parse_layout(r#"{"version":9,"top":{"size":40,"items":["tabs"]}}"#);
    assert!(w.iter().any(|s| s.contains("버전")));
    assert_eq!(l.bar(Edge::Top).unwrap().items, vec![Item::Tabs]);
}

#[test]
fn bad_mode_falls_back_to_fixed() {
    let (l, w) = parse_layout(r#"{"top":{"size":40,"mode":"floaty","items":["tabs"]}}"#);
    assert_eq!(l.bar(Edge::Top).unwrap().mode, BarMode::Fixed);
    assert_eq!(w.len(), 1);
}

#[test]
fn array_stacks_bars_outer_first() {
    let (l, w) = parse_layout(r#"{"top":[{"size":34,"items":["tabs"]},{"size":40,"items":["address"]}]}"#);
    assert!(w.is_empty());
    let top = l.bars(Edge::Top);
    assert_eq!(top.len(), 2);
    assert_eq!(top[1].items, vec![Item::Address]);
}

#[test]
fn default_is_left_sidebar_with_vertical_tabs() {
    let l = Layout::default_layout();
    assert!(l.bars(Edge::Top).is_empty());
    let left = l.bar(Edge::Left).unwrap();
    assert_eq!(left.mode, BarMode::Fixed);
    assert_eq!(left.items.last(), Some(&Item::Tabs));
    assert!(left.items.contains(&Item::Address));
}

#[test]
fn top_preset_is_tab_row_then_toolbar() {
    let l = Layout::preset("top");
    let top = l.bars(Edge::Top);
    assert_eq!(top[0].items, vec![Item::Tabs, Item::NewTab]);
    assert_eq!(top[1].items[3], Item::Address);
    assert!(top[0].size >= 40);
    assert_eq!(Layout::preset("sidebar"), Layout::default_layout());
    assert_eq!(Layout::preset("??"), Layout::default_layout());
}

#[test]
fn compact_hides_every_bar() {
    let l = effective(None, "top", true, None);
    assert!(Edge::ALL.iter().all(|&e| l.bars(e).iter().all(|b| b.mode == BarMode::AutoHide)));
    assert_eq!(l.top.len(), 2);
    let plain = effective(None, "top", false, None);
    assert_eq!(plain, Layout::top_tabs_layout());
}

#[test]
fn pack_layout_wins_over_preset() {
    let (pack, _) = parse_layout(r#"{"right":{"items":["tabs"]}}"#);
    let l = effective(Some(&pack), "top", false, None);
    assert!(l.top.is_empty());
    assert_eq!(l.bar(Edge::Right).unwrap().items, vec![Item::Tabs]);
}

#[test]
fn horizontal_row_moves_plus_into_tab_strip() {
    let r = rows(&[Item::Tabs, Item::NewTab], false);
    assert_eq!(r, vec![Row { items: vec![Item::Tabs], tabs_plus: true }]);
    // not directly after tabs: stays a button
    let r = rows(&[Item::NewTab, Item::Tabs], false);
    assert_eq!(r[0].items, vec![Item::NewTab, Item::Tabs]);
    assert!(!r[0].tabs_plus);
}

#[test]
fn vertical_rows_group_buttons() {
    let r = rows(&Layout::default_layout().left[0].items, true);
    let items: Vec<Vec<Item>> = r.iter().map(|r| r.items.clone()).collect();
    assert_eq!(
        items,
        vec![
            vec![Item::Back, Item::Forward, Item::Reload, Item::Spacer, Item::Downloads, Item::Menu],
            vec![Item::Address],
            vec![Item::Tabs],
        ]
    );
    // "new tab" next to the list became its row under the divider
    assert!(r[2].tabs_plus);
    assert!(r[2].stretches());
    assert!(!r[0].stretches());
    // away from the list it keeps its own row
    let r = rows(&[Item::NewTab, Item::Address, Item::Tabs], true);
    assert_eq!(r.len(), 3);
    assert!(!r[2].tabs_plus);
}

#[test]
fn vertical_lone_spacers_become_one_stretch_row() {
    let r = rows(&[Item::Tabs, Item::Spacer, Item::Spacer, Item::Address, Item::Spacer], true);
    assert_eq!(r.len(), 4);
    assert_eq!(r[1].items, vec![Item::Spacer]);
    assert!(r[1].stretches());
    assert!(r[3].stretches());
}

#[test]
fn side_width_applies_to_tab_sidebar_only_and_clamps() {
    let l = effective(None, "sidebar", false, Some(320));
    assert_eq!(l.bar(Edge::Left).unwrap().size, 320);
    assert_eq!(effective(None, "sidebar", false, Some(9000)).bar(Edge::Left).unwrap().size, SIDE_MAX);
    assert_eq!(effective(None, "sidebar", false, Some(10)).bar(Edge::Left).unwrap().size, SIDE_MIN);
    // top tabs: nothing on the sides to resize
    assert_eq!(effective(None, "top", false, Some(320)), Layout::top_tabs_layout());
    // a side bar without tabs keeps its size
    let (pack, _) = parse_layout(r#"{"top":{"items":["tabs"]},"left":{"size":50,"items":["panels"]}}"#);
    assert_eq!(effective(Some(&pack), "x", false, Some(300)).bar(Edge::Left).unwrap().size, 50);
}

#[test]
fn dragging_below_min_collapses() {
    assert_eq!(side_drag(250.4), SideDrag::Width(250));
    assert_eq!(side_drag(SIDE_MIN as f32), SideDrag::Width(SIDE_MIN));
    assert_eq!(side_drag(SIDE_MIN as f32 - 1.0), SideDrag::Collapse);
    assert_eq!(side_drag(0.0), SideDrag::Collapse);
    assert_eq!(side_drag(-30.0), SideDrag::Collapse);
    assert_eq!(side_drag(f32::NAN), SideDrag::Collapse);
    assert_eq!(side_drag(2000.0), SideDrag::Width(SIDE_MAX));
}

#[test]
fn compact_tab_panel_is_minimum_width() {
    let l = effective(None, "sidebar", true, Some(400));
    let left = l.bar(Edge::Left).unwrap();
    assert_eq!(left.mode, BarMode::AutoHide);
    assert_eq!(left.size, SIDE_MIN);
    // pinned again: the chosen width comes back
    assert_eq!(effective(None, "sidebar", false, Some(400)).bar(Edge::Left).unwrap().size, 400);
}
