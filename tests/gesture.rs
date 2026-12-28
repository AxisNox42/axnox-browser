use lepton::gesture::{action, covering, id, label, Action, Choices, Dir, Drawing, site, ACTIONS, SHAPES};
use lepton::keys::Shortcut;
use Dir::*;

/// Draws through the corners in small steps, like a mouse does.
fn draw(corners: &[(f32, f32)]) -> Drawing {
    let mut d = Drawing::new(corners[0].0, corners[0].1);
    for w in corners.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        let n = ((x1 - x0).hypot(y1 - y0) / 3.).ceil().max(1.);
        for i in 1..=n as i32 {
            let t = i as f32 / n;
            d.to(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        }
    }
    d
}

#[test]
fn straight_strokes() {
    for (to, dir) in [((0., 100.), Left), ((200., 100.), Right), ((100., 0.), Up), ((100., 200.), Down)] {
        assert_eq!(draw(&[(100., 100.), to]).dirs(), [dir]);
    }
}

#[test]
fn a_shaky_click_is_a_click() {
    let d = draw(&[(100., 100.), (106., 103.), (99., 98.)]);
    assert!(!d.started());
    assert_eq!(d.dirs(), []);
}

#[test]
fn a_slightly_slanted_or_wobbly_line_is_one_stroke() {
    assert_eq!(draw(&[(300., 100.), (100., 150.)]).dirs(), [Left]);
    assert_eq!(draw(&[(300., 100.), (240., 112.), (180., 96.), (100., 108.)]).dirs(), [Left]);
}

#[test]
fn a_diagonal_has_no_direction() {
    let d = draw(&[(100., 100.), (200., 200.)]);
    assert!(d.started());
    assert_eq!(d.dirs(), []);
}

#[test]
fn corners_and_round_trips() {
    assert_eq!(draw(&[(100., 100.), (100., 180.), (180., 180.)]).dirs(), [Down, Right]);
    assert_eq!(draw(&[(100., 100.), (100., 20.), (180., 20.)]).dirs(), [Up, Right]);
    assert_eq!(draw(&[(100., 100.), (100., 20.), (100., 100.)]).dirs(), [Up, Down]);
    // a rounded corner
    assert_eq!(draw(&[(100., 100.), (100., 160.), (105., 172.), (117., 178.), (180., 180.)]).dirs(), [Down, Right]);
}

#[test]
fn a_small_hook_at_the_end_does_not_count() {
    assert_eq!(draw(&[(200., 100.), (100., 100.), (100., 115.)]).dirs(), [Left]);
}

#[test]
fn whale_shapes() {
    let k = |s| Some(Action::Key(s));
    let act = |d: &[Dir]| action(d, &Choices::new());
    assert_eq!(act(&[Left]), Some(Action::Back));
    assert_eq!(act(&[Right]), Some(Action::Forward));
    assert_eq!(act(&[Up]), None);
    assert_eq!(act(&[Down]), None);
    assert_eq!(act(&[Left, Right]), Some(Action::Home));
    assert_eq!(act(&[Right, Left]), Some(Action::Home));
    assert_eq!(act(&[Up, Down]), Some(Action::Reload));
    assert_eq!(act(&[Down, Up]), Some(Action::Reload));
    assert_eq!(act(&[Up, Left]), k(Shortcut::NewWindow));
    assert_eq!(act(&[Up, Right]), k(Shortcut::NewTab));
    assert_eq!(act(&[Down, Left]), k(Shortcut::NewPrivateWindow));
    assert_eq!(act(&[Down, Right]), k(Shortcut::CloseTab));
    assert_eq!(act(&[Left, Up]), k(Shortcut::Fullscreen));
    assert_eq!(act(&[Left, Down]), k(Shortcut::Reopen));
    assert_eq!(act(&[Right, Up]), Some(Action::Maximize));
    assert_eq!(act(&[Right, Down]), Some(Action::Minimize));
    assert_eq!(act(&[]), None);
    assert_eq!(act(&[Left, Down, Right]), None);
}

#[test]
fn own_choices_win() {
    let own: Choices = [("up", "top"), ("left", "none"), ("right", "no-such-action"), ("no-such-shape", "back")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    assert_eq!(action(&[Up], &own), Some(Action::Top));
    assert_eq!(action(&[Left], &own), None);
    assert_eq!(action(&[Right], &own), Some(Action::Forward));
    assert_eq!(action(&[Down, Right], &own), Some(Action::Key(Shortcut::CloseTab)));
}

#[test]
fn every_one_or_two_stroke_shape_is_there_once() {
    for a in [Left, Right, Up, Down] {
        for b in [Left, Right, Up, Down] {
            let dirs: &[Dir] = if a == b { &[a] } else { &[a, b] };
            assert_eq!(SHAPES.iter().filter(|(_, d, _)| *d == dirs).count(), 1, "{dirs:?}");
        }
    }
    assert_eq!(SHAPES.len(), 16);
}

#[test]
fn names_are_unique_and_defaults_can_be_chosen() {
    let ids: std::collections::HashSet<_> = ACTIONS.iter().map(|(i, ..)| i).collect();
    let names: std::collections::HashSet<_> = ACTIONS.iter().map(|(.., l)| l).collect();
    assert_eq!((ids.len(), names.len()), (ACTIONS.len(), ACTIONS.len()));
    for (_, _, a) in SHAPES {
        assert!(!label(*a).is_empty() && ACTIONS.iter().any(|(i, x, _)| x == a && *i == id(*a)));
    }
}

#[test]
fn sites_are_hosts_of_web_pages() {
    assert_eq!(site("https://www.example.com/a?b").as_deref(), Some("example.com"));
    assert_eq!(site("http://localhost:5178/x").as_deref(), Some("localhost"));
    for u in ["lepton://settings", "about:blank", "file:///C:/a.html", "", "not a url"] {
        assert_eq!(site(u), None, "{u}");
    }
}

#[test]
fn an_entry_covers_its_subdomains_only() {
    let list = ["example.com".to_string(), "a.test".into(), String::new()];
    assert_eq!(covering(&list, "example.com"), Some("example.com"));
    assert_eq!(covering(&list, "app.example.com"), Some("example.com"));
    assert_eq!(covering(&list, "notexample.com"), None);
    assert_eq!(covering(&list, "example.com.evil.org"), None);
    assert_eq!(covering(&list, "test"), None);
    assert_eq!(covering(&list, "b.org"), None);
}
