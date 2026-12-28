use lepton::pointer::{Pointer, Seen};

fn at(x: i32, y: i32) -> Seen {
    Seen { over: true, at: (x, y), screen: (x, y), front: true, ..Default::default() }
}

#[test]
fn a_moving_pointer_is_reported_where_it_is() {
    let mut p = Pointer::default();
    assert!(p.step(at(700, 400)).inside);
    let t = p.step(at(2, 400));
    assert_eq!((t.inside, t.at), (true, (2, 400)));
}

#[test]
fn a_window_that_comes_to_a_resting_pointer_does_not_feel_it() {
    let mut p = Pointer::default();
    let covered = Seen { over: false, front: false, ..at(2, 400) };
    p.step(covered);
    assert!(!p.step(at(2, 400)).inside, "Alt+Tab with the mouse left at the edge");
    assert!(!p.step(at(4, 401)).inside, "a wobble is not a move");
    assert!(p.step(at(2, 420)).inside, "moved");
    assert!(p.step(at(2, 400)).inside, "and back: a real visit now");
}

#[test]
fn it_parks_again_after_every_cover() {
    let mut p = Pointer::default();
    p.step(at(700, 400));
    p.step(at(2, 400));
    p.step(Seen { over: false, ..at(2, 400) });
    assert!(!p.step(at(2, 400)).inside);
}

#[test]
fn a_pointer_that_moves_in_counts_at_once() {
    let mut p = Pointer::default();
    p.step(Seen { over: false, ..at(-300, 400) });
    assert!(p.step(at(2, 400)).inside);
}

#[test]
fn a_click_wakes_a_resting_pointer() {
    let mut p = Pointer::default();
    p.step(Seen { over: false, ..at(2, 400) });
    p.step(at(2, 400));
    assert!(p.step(Seen { down: true, ..at(2, 400) }).inside);
}

#[test]
fn leaving_the_front_is_told_once() {
    let mut p = Pointer::default();
    p.step(at(700, 400));
    let away = Seen { front: false, ..at(700, 400) };
    assert!(p.step(away).left);
    assert!(!p.step(away).left);
    assert!(!p.step(at(700, 400)).left);
}

#[test]
fn a_press_is_told_once_and_only_on_the_window() {
    let mut p = Pointer::default();
    p.step(at(700, 400));
    let held = Seen { down: true, ..at(700, 400) };
    assert!(p.step(held).pressed);
    assert!(!p.step(held).pressed);
    assert!(p.step(Seen { tapped: true, ..at(700, 400) }).pressed, "a tap between two readings");
    assert!(!p.step(Seen { over: false, tapped: true, ..at(700, 400) }).pressed);
    // held since before the first reading (the press that opened the window)
    assert!(!Pointer::default().step(held).pressed);
}

#[test]
fn moves_count_only_real_ones() {
    let mut p = Pointer::default();
    assert_eq!(p.step(at(100, 300)).moves, 0, "where it was found is no move");
    assert_eq!(p.step(at(102, 300)).moves, 0);
    assert_eq!(p.step(at(110, 300)).moves, 1);
    assert_eq!(p.step(at(110, 300)).moves, 1);
}
