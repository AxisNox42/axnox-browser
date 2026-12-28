use lepton::ctxmenu::{as_address, build, short, EngineItem, Kind, Nav, PageCmd, Row, Target};

fn item(id: i32, name: &str) -> EngineItem {
    EngineItem { id, name: name.into(), label: format!("&{name}"), enabled: true, checked: None }
}

fn labels(rows: &[Row]) -> Vec<String> {
    rows.iter().map(|r| format!("{}{}", if r.gap { "| " } else { "" }, r.label)).collect()
}

#[test]
fn linked_image_shows_link_then_image_rows() {
    let t = Target {
        kind: Kind::Image,
        link: Some("https://a.com/x".into()),
        src: Some("https://img.a.com/p.png".into()),
        page: "https://a.com".into(),
        ..Target::default()
    };
    let items = vec![item(1, "openLinkInNewWindow"), item(2, "copyLinkLocation"), item(3, "copyImage"), item(4, "saveImageAs"), item(5, "copyImageLocation"), item(6, "inspectElement")];
    let rows = build(&t, &items, Nav::default(), "Google", false);
    assert_eq!(
        labels(&rows),
        [
            "새 탭에서 열기", "뒤에서 열기", "오른쪽에 나란히 열기", "떠 있는 창으로 열기",
            "| 링크 주소 복사",
            "| 이미지 복사", "이미지 저장", "이미지 주소 복사",
            "| 새 탭에서 이미지 열기", "이 이미지로 검색",
            "| 검사",
        ]
    );
    assert_eq!(rows[5].cmd, PageCmd::Engine(3));
    assert!(!rows.iter().any(|r| r.cmd == PageCmd::Engine(1)), "the engine's new-window row is left out");
}

#[test]
fn dual_tab_row_only_where_it_fits() {
    let t = Target { link: Some("https://a.com/x".into()), dual: true, ..Target::default() };
    let rows = build(&t, &[], Nav::default(), "", false);
    assert!(rows.iter().any(|r| r.cmd == PageCmd::OpenDual("https://a.com/x".into())));
    let rows = build(&Target { link: Some("mailto:a@b.c".into()), ..t }, &[], Nav::default(), "", false);
    assert!(!rows.iter().any(|r| matches!(r.cmd, PageCmd::OpenDual(_))));
}

#[test]
fn missing_engine_rows_are_not_shown() {
    // a cross-origin image the engine cannot copy
    let t = Target { kind: Kind::Image, src: Some("data:image/png;base64,AA".into()), ..Target::default() };
    let rows = build(&t, &[item(4, "saveImageAs")], Nav::default(), "", false);
    assert_eq!(labels(&rows), ["이미지 저장"]);
}

#[test]
fn text_field_has_spelling_first_then_edit_rows() {
    let t = Target { kind: Kind::Selection, editable: true, selection: Some("helo".into()), ..Target::default() };
    let mut s = item(10, "other");
    s.label = "hello".into();
    let mut paste = item(15, "paste");
    paste.enabled = false;
    let items = vec![s, item(11, "undo"), item(12, "redo"), item(13, "cut"), item(14, "copy"), paste, item(16, "selectAll")];
    let rows = build(&t, &items, Nav::default(), "Google", false);
    assert_eq!(labels(&rows), ["hello", "| Google에서 \"helo\" 검색", "| 실행 취소", "다시 실행", "| 잘라내기", "복사", "붙여넣기", "모두 선택"]);
    assert!(!rows.iter().find(|r| r.label == "붙여넣기").unwrap().enabled);
    assert_eq!(rows.iter().find(|r| r.label == "복사").unwrap().keys, "Ctrl+C");
}

#[test]
fn page_rows_and_internal_pages() {
    let t = Target { page: "https://a.com/".into(), ..Target::default() };
    let items = vec![item(1, "back"), item(2, "saveAs"), item(3, "print"), item(4, "inspectElement")];
    let rows = build(&t, &items, Nav { back: true, forward: false }, "", false);
    assert_eq!(
        labels(&rows),
        ["뒤로", "앞으로", "새로 고침", "| 페이지 주소 복사", "다른 이름으로 저장", "인쇄", "| 보이는 화면 캡처해 복사", "보이는 화면 캡처해 저장", "| 검사"]
    );
    assert!(rows[0].enabled && !rows[1].enabled);
    assert!(!rows.iter().any(|r| r.cmd == PageCmd::SiteGestures || r.cmd == PageCmd::SiteDark));
    let dark = build(&Target { dark_off: Some(false), ..t.clone() }, &items, Nav::default(), "", false);
    assert!(dark.iter().any(|r| r.cmd == PageCmd::SiteDark && r.label == lepton::menus::site_dark(false)));
    for (off, word) in [(false, "끄기"), (true, "켜기")] {
        let rows = build(&Target { gestures_off: Some(off), ..t.clone() }, &items, Nav::default(), "", false);
        assert!(rows.iter().any(|r| r.cmd == PageCmd::SiteGestures && r.label.ends_with(word)));
    }

    let t = Target { page: "lutra://settings".into(), internal: true, ..Target::default() };
    assert_eq!(labels(&build(&t, &items, Nav::default(), "", false)), ["뒤로", "앞으로", "새로 고침"]);
}

#[test]
fn selected_address_and_extension_rows() {
    let t = Target { kind: Kind::Selection, selection: Some("  example.com/docs ".into()), page: "https://a.com".into(), ..Target::default() };
    let mut ext = item(30, "other");
    ext.label = "uBlock Origin Lite".into();
    let rows = build(&t, &[item(20, "copy"), ext.clone()], Nav::default(), "Naver", false);
    assert_eq!(labels(&rows), ["복사", "example.com/docs 열기", "Naver에서 \"example.com/docs\" 검색", "| uBlock Origin Lite"]);

    assert_eq!(rows[1].cmd, PageCmd::OpenTab("https://example.com/docs".into()));
    assert_eq!(rows[2].cmd, PageCmd::Search("example.com/docs".into()));
    // Edge-only rows the engine calls "other" stay out; inspect is last
    let t = Target { kind: Kind::Selection, editable: true, selection: Some("x".into()), ..Target::default() };
    let mut pw = item(40, "other");
    pw.label = "암호 가져오기".into();
    let mut dir = item(41, "other");
    dir.label = "쓰기 방향(W) › 기본값(&D)".into();
    let rows = build(&t, &[item(42, "emoji"), pw, item(43, "cut"), dir, ext.clone(), item(44, "inspectElement")], Nav::default(), "", false);
    assert_eq!(labels(&rows), ["\"x\" 검색", "| 잘라내기", "이모지", "| uBlock Origin Lite", "| 검사"]);
}

#[test]
fn video_rows_and_checked_state() {
    let t = Target { kind: Kind::Video, src: Some("https://v.com/a.mp4".into()), ..Target::default() };
    let mut lp = item(1, "loop");
    lp.checked = Some(true);
    let rows = build(&t, &[lp, item(2, "showAllControls"), item(5, "saveVideoFrameAs"), item(3, "saveMediaAs"), item(4, "pictureInPicture")], Nav::default(), "", false);
    assert_eq!(labels(&rows), ["PIP로 보기", "반복 재생", "컨트롤 보이기", "지금 장면 저장", "저장", "동영상 주소 복사"]);
    assert_eq!(rows.iter().map(|r| r.checked).collect::<Vec<_>>(), [false, true, false, false, false, false]);
}

#[test]
fn helpers() {
    assert_eq!(short("a  b\nc", 10), "a b c");
    assert_eq!(short("abcdefghijk", 4), "abcd…");
    assert_eq!(as_address("rust-lang.org"), Some("https://rust-lang.org/".into()));
    assert_eq!(as_address("hello world"), None);
    assert_eq!(as_address("hello"), None);
}

#[test]
fn bracketed_keyboard_marks_are_dropped() {
    let t = Target { kind: Kind::Page, page: "https://a.com".into(), ..Target::default() };
    let mut ext = item(30, "other");
    ext.label = "동영상 프레임을 다른 이름으로 저장(&F)…".into();
    let rows = build(&t, &[ext], Nav::default(), "", false);
    assert!(labels(&rows).iter().any(|l| l.ends_with("동영상 프레임을 다른 이름으로 저장…")), "{:?}", labels(&rows));
}
