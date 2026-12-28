use lepton::keys::*;

const CTRL: Mods = Mods { main: true, shift: false, alt: false };

#[test]
fn finds_by_key_and_modifiers() {
    assert_eq!(find('T' as u32, CTRL), Some(Shortcut::NewTab));
    assert_eq!(find('N' as u32, CTRL), Some(Shortcut::NewWindow));
    assert_eq!(find('N' as u32, Mods { shift: true, ..CTRL }), Some(Shortcut::NewPrivateWindow));
    assert_eq!(find('M' as u32, CTRL), Some(Shortcut::MuteTab));
    assert_eq!(find('A' as u32, Mods { shift: true, ..CTRL }), Some(Shortcut::SearchTabs));
    assert_eq!(find('T' as u32, Mods { shift: true, ..CTRL }), Some(Shortcut::Reopen));
    assert_eq!(find('T' as u32, Mods::default()), None);
    assert_eq!(find(0x34, CTRL), Some(Shortcut::TabAt(3)));
    assert_eq!(find(0x39, CTRL), Some(Shortcut::LastTab));
}

/// The space bar (Figma's hand tool, page scrolling) always belongs to the page.
#[test]
fn space_bar_is_never_taken() {
    for main in [false, true] {
        for shift in [false, true] {
            for alt in [false, true] {
                assert_eq!(find(0x20, Mods { main, shift, alt }), None);
            }
        }
    }
}

#[test]
fn every_key_means_one_thing() {
    for (i, a) in BINDINGS.iter().enumerate() {
        for b in &BINDINGS[i + 1..] {
            assert!((a.vk, a.mods) != (b.vk, b.mods), "{} and {}", a.id, b.id);
            assert!(a.id != b.id);
        }
    }
}

#[test]
fn labels() {
    assert_eq!(label(Shortcut::SplitRight, false), "Ctrl+Alt+\\");
    assert_eq!(label(Shortcut::FocusAddress, false), "Ctrl+L");
    assert_eq!(label(Shortcut::Help, false), "F1");
    assert_eq!(label(Shortcut::Reopen, true), "⇧⌘T");
    assert_eq!(label(Shortcut::NextTab, true), "Ctrl+Tab");
}

#[test]
fn mac_rules() {
    assert_eq!(find_mac('T' as u32, true, false, false, false), Some(Shortcut::NewTab));
    assert_eq!(find_mac('T' as u32, false, true, false, false), None);
    assert_eq!(find_mac(0x09, false, true, true, false), Some(Shortcut::PrevTab));
    assert_eq!(find_mac('D' as u32, false, false, false, true), None);
}

#[test]
fn keymap_overrides_and_disables() {
    let (bs, warn) = parse_keymap(r#"{"search-tabs":"Ctrl+K","mute-tab":"","unknown":"Ctrl+Q","history":"bad+key+extra"}"#);
    assert_eq!(warn.len(), 2);
    assert!(bs.iter().any(|b| b.id == "search-tabs" && b.vk == b'K' as u32 && b.mods == CTRL));
    assert!(!bs.iter().any(|b| b.id == "mute-tab"));
}
