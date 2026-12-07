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
fn default_is_tab_row_then_toolbar() {
    let l = Layout::default_layout();
    let top = l.bars(Edge::Top);
    assert_eq!(top[0].items, vec![Item::Tabs, Item::NewTab]);
    assert_eq!(top[1].items[3], Item::Address);
    assert!(l.bars(Edge::Left).is_empty());
}
