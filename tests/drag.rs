use lepton::drag::{TabList, Target};
use lepton::split::Rect;

const PAGE: Rect = Rect { x: 6., y: 6., w: 1250., h: 770. };

/// The side list in the slide-in panel of compact mode: it lies over the page area.
fn floating(saved: usize) -> TabList {
    let space_h = 36. * saved.max(1) as f32;
    TabList { area: Rect { x: 20., y: 98., w: 164., h: 660. }, vertical: true, step: 36., space_y: 26., divider_y: 26. + space_h, divider_h: 30., temp_y: 26. + space_h + 30. + 36. }
}

#[test]
fn drop_on_empty_space_saves_although_panel_covers_the_page() {
    let l = floating(0);
    // dragged from the first one-time row up to the "drop here" box
    assert_eq!(l.target(PAGE, 90., 140., 30.), Target::Space(0));
}

#[test]
fn drop_below_divider_unsaves() {
    let l = floating(2);
    assert_eq!(l.target(PAGE, 90., 300., l.temp_y + 36. + 4.), Target::Temporary(1));
}

#[test]
fn reorder_inside_space() {
    assert_eq!(floating(3).target(PAGE, 90., 200., 26. + 36. * 2.), Target::Space(2));
}

#[test]
fn rows_above_the_list_still_count_as_the_top_of_space() {
    // over the panel's toolbar, not over the list itself
    assert_eq!(floating(0).target(PAGE, 90., 40., -60.), Target::Space(0));
}

#[test]
fn beyond_the_panel_is_the_page() {
    assert_eq!(floating(0).target(PAGE, 600., 300., 200.), Target::Page);
}

#[test]
fn fixed_sidebar_and_page_next_to_it() {
    let l = TabList { area: Rect { x: 8., y: 90., w: 244., h: 700. }, ..floating(1) };
    let page = Rect { x: 260., y: 6., w: 900., h: 770. };
    assert_eq!(l.target(page, 100., 120., 26.), Target::Space(0));
    assert_eq!(l.target(page, 500., 300., 26.), Target::Page);
}

#[test]
fn top_strip() {
    let l = TabList { area: Rect { x: 6., y: 4., w: 1200., h: 32. }, vertical: false, step: 200., space_y: 0., divider_y: 0., divider_h: 0., temp_y: 0. };
    let page = Rect { x: 6., y: 88., w: 1200., h: 600. };
    assert_eq!(l.target(page, 450., 20., 410.), Target::Strip(2));
    assert_eq!(l.target(page, 450., 300., 410.), Target::Page);
}
