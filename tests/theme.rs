use lepton::theme::*;

#[test]
fn partial_override_keeps_rest() {
    let (t, w) = parse_theme(r##"{"bg":"#000000"}"##);
    assert!(w.is_empty());
    assert_eq!(t.bg, Rgb(0, 0, 0));
    assert_eq!(t.s1, Theme::v2_default().s1);
}

#[test]
fn bad_color_ignored_with_warning() {
    let (t, w) = parse_theme(r#"{"bg":"blue"}"#);
    assert_eq!(t.bg, Theme::v2_default().bg);
    assert_eq!(w.len(), 1);
}

#[test]
fn three_digit_hex_ok() {
    let (t, _) = parse_theme(r##"{"text-2":"#fff"}"##);
    assert_eq!(t.text2, Rgb(255, 255, 255));
}

#[test]
fn density_clamped() {
    let (t, w) = parse_theme(r#"{"density":3.0}"#);
    assert_eq!(t.density, 1.5);
    assert_eq!(w.len(), 1);
    let (t, _) = parse_theme(r#"{"density":0.1}"#);
    assert_eq!(t.density, 0.75);
}

#[test]
fn bad_json_default() {
    let (t, w) = parse_theme("nope");
    assert_eq!(t, Theme::v2_default());
    assert_eq!(w.len(), 1);
}

#[test]
fn v2_values() {
    let t = Theme::v2_default();
    assert_eq!(t.bg, Rgb(0x12, 0x13, 0x15));
    assert_eq!(t.text3, Rgb(0x90, 0x93, 0x9b));
    assert_eq!(t.radius, 8);
}

#[test]
fn sizes_read_and_clamped() {
    let (t, w) = parse_theme(r#"{"font-size":15,"tab-height":99,"gap":10,"animation-ms":0}"#);
    assert_eq!((t.font_size, t.tab_height, t.gap, t.animation_ms), (15, 52, 10, 0));
    assert_eq!(w.len(), 1);
}
