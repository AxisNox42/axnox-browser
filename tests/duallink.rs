use lepton::duallink::{follows_link, is_web, Nav};
use lepton::split::*;

fn link() -> Nav<'static> {
    Nav { url: "https://a.com/x", method: "GET", transition: 0, main_frame: true, gesture: true, redirect: false }
}

#[test]
fn only_followed_links_go_to_the_other_pane() {
    assert!(follows_link(&link()));
    // a link with extra marks (start and end of a chain) is still a link
    assert!(follows_link(&Nav { transition: 0x3000_0000, ..link() }));
    for (what, n) in [
        ("typed address", Nav { transition: 1, ..link() }),
        ("form", Nav { transition: 7, ..link() }),
        ("reload", Nav { transition: 8, ..link() }),
        ("back", Nav { transition: 0x0100_0000, ..link() }),
        ("post", Nav { method: "POST", ..link() }),
        ("redirect", Nav { redirect: true, ..link() }),
        ("by itself", Nav { gesture: false, ..link() }),
        ("iframe", Nav { main_frame: false, ..link() }),
        ("mail", Nav { url: "mailto:a@b.c", ..link() }),
    ] {
        assert!(!follows_link(&n), "{what}");
    }
}

#[test]
fn a_page_cannot_send_odd_addresses() {
    assert!(is_web("http://a.com") && is_web("https://a.com"));
    for u in ["lutra://settings", "https:evil", "file:///c:/x", "javascript:1", "chrome://settings", ""] {
        assert!(!is_web(u), "{u}");
    }
}

fn two() -> (Board, GroupId) {
    let mut b = Board::default();
    let g = b.split(1, 2, Side::Right, SplitMode::Simple).unwrap();
    (b, g)
}

#[test]
fn links_go_one_way_and_only_when_on() {
    let (mut b, g) = two();
    assert_eq!(b.link_target(1), None);
    assert!(b.set_linked(g, true));
    assert_eq!((b.link_target(1), b.link_target(2), b.link_target(9)), (Some(2), None, None));
    assert_eq!(b.link_sources(), vec![1]);
    b.set_linked(g, false);
    assert_eq!(b.link_target(1), None);
}

#[test]
fn swap_changes_sides_and_keeps_the_divider() {
    let (mut b, g) = two();
    b.set_linked(g, true);
    b.set_focus(1);
    let area = Rect { x: 0., y: 0., w: 1006., h: 600. };
    b.set_ratio(g, &[], 300., area, GAP);
    let before = pane_rects(&b.group_of(1).unwrap().root, area, GAP);
    assert!(b.swap(g));
    let after = pane_rects(&b.group_of(1).unwrap().root, area, GAP);
    assert_eq!((after[0].0, after[0].1), (2, before[0].1));
    assert_eq!(b.link_target(2), Some(1));
    assert_eq!(b.group_of(1).unwrap().focus, 1);
}

#[test]
fn a_third_pane_or_a_closed_one_ends_it() {
    let (mut b, g) = two();
    b.set_linked(g, true);
    b.split(2, 3, Side::Bottom, SplitMode::Tile).unwrap();
    assert_eq!(b.link_target(1), None);
    assert!(!b.set_linked(g, true) && !b.swap(g));
    b.remove(3);
    assert_eq!(b.link_target(1), None);
    b.set_linked(g, true);
    b.remove(2);
    assert_eq!(b.link_target(1), None);
    assert!(b.link_sources().is_empty());
}

#[test]
fn a_tab_put_in_the_second_pane_takes_the_links() {
    let (mut b, g) = two();
    b.set_linked(g, true);
    b.replace(2, 5);
    assert_eq!(b.link_target(1), Some(5));
}

#[test]
fn kept_in_the_session_and_old_sessions_still_open() {
    let (mut b, g) = two();
    b.set_linked(g, true);
    let (groups, _) = b.to_session(&|t| Some(t as usize - 1));
    assert!(groups[0].linked);
    let back = Board::from_session(&groups, &[], &|i| Some(i as _));
    assert_eq!(back.link_target(0), Some(1));
    let old: lepton::store::SessionGroup = serde_json::from_str(r#"{"root":{"Split":{"row":true,"ratio":0.5,"a":{"Leaf":0},"b":{"Leaf":1}}},"focus":0}"#).unwrap();
    assert!(!old.linked);
}
