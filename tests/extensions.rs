use lepton::extensions::*;
use std::io::{Cursor, Write};

fn zip_of(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap()
}

const UBOL: &str = "ddkjiahejlhfcafbddmgiahcphecmpfh";

#[test]
fn finds_the_id_in_a_store_address() {
    let at = |p: &str| store_id(&format!("{STORE}{p}")).map(String::from);
    assert_eq!(at(&format!("detail/ublock-origin-lite/{UBOL}")).as_deref(), Some(UBOL));
    assert_eq!(at(&format!("detail/{UBOL}?hl=ko")).as_deref(), Some(UBOL));
    assert_eq!(at(&format!("detail/x/{UBOL}/reviews")).as_deref(), Some(UBOL));
    assert_eq!(at("category/extensions"), None);
    assert_eq!(at(&format!("search/x?q={UBOL}")), None);
    assert_eq!(store_id(&format!("https://evil.example/detail/{UBOL}")), None);
    assert!(CATALOG.iter().all(|e| is_id(e.id)));
}

#[test]
fn reads_the_stores_answer() {
    let x = |url: &str, sha: &str| format!(r#"<gupdate protocol="2.0"><app appid="a" status="ok"><updatecheck codebase="{url}" hash_sha256="{sha}" size="5" version="1.2"/></app></gupdate>"#);
    let url = "https://clients2.googleusercontent.com/crx/blobs/abc/X.crx";
    let r = read_check(&x(url, &"A1".repeat(32))).unwrap();
    assert_eq!((r.version.as_str(), r.url.as_str(), r.sha256), ("1.2", url, "a1".repeat(32)));
    assert!(read_check(&x("https://evil.example/X.crx", &"A1".repeat(32))).is_none());
    assert!(read_check(&x(url, "")).is_none());
    assert!(read_check(r#"<app status="error-unknownApplication"/>"#).is_none());
}

#[test]
fn takes_the_key_that_makes_the_id() {
    // header { 2: proof { 1: "other" }, 2: proof { 1: "key" } }; sha256("key") = 2c70e12b7a0646f9…
    let head = b"\x12\x07\x0a\x05other\x12\x05\x0a\x03key";
    let mut crx = b"Cr24\x03\0\0\0".to_vec();
    crx.extend((head.len() as u32).to_le_bytes());
    crx.extend(head);
    let id: String = "2c70e12b7a0646f92279f427c7b38e73".chars().map(|c| (b'a' + c.to_digit(16).unwrap() as u8) as char).collect();
    assert_eq!(crx_key(&crx[..], &id).as_deref(), Some("a2V5"));
    assert_eq!(crx_key(&crx[..], UBOL), None);
    assert_eq!(crx_key(&b"PK\x03\x04zip"[..], UBOL), None);
}

#[test]
fn store_key_replaces_and_drops_signatures() {
    let (t, _) = manifest(r#"{"name":"a","key":"old"}"#);
    std::fs::create_dir(t.path().join("_metadata")).unwrap();
    pin_key(t.path(), "a2V5").unwrap();
    assert!(std::fs::read_to_string(t.path().join("manifest.json")).unwrap().contains("a2V5"));
    assert!(!t.path().join("_metadata").exists());
}

#[test]
fn unpacks_zip_crx_and_single_folder() {
    let t = tempfile::tempdir().unwrap();
    let root = unpack(zip_of(&[("manifest.json", "{}"), ("a/b.js", "x")]), &t.path().join("1")).unwrap();
    assert!(root.join("a/b.js").is_file());
    let root = unpack(zip_of(&[("ext/manifest.json", "{}")]), &t.path().join("2")).unwrap();
    assert!(root.ends_with("ext"));
    // crx: bytes in front of the zip
    let mut crx = b"Cr24\x03\0\0\0\x04\0\0\0abcd".to_vec();
    crx.extend(zip_of(&[("manifest.json", "{}")]).into_inner());
    assert!(unpack(Cursor::new(crx), &t.path().join("3")).is_ok());
    assert!(unpack(Cursor::new(b"nope".to_vec()), &t.path().join("4")).is_err());
    assert!(unpack(zip_of(&[("readme", "x")]), &t.path().join("5")).is_err());
}

#[test]
fn never_writes_outside_the_folder() {
    let t = tempfile::tempdir().unwrap();
    let r = unpack(zip_of(&[("../evil.txt", "x"), ("manifest.json", "{}")]), &t.path().join("in"));
    assert!(r.is_err());
    assert!(!t.path().join("evil.txt").exists());
}

fn manifest(json: &str) -> (tempfile::TempDir, Result<Manifest, String>) {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("manifest.json"), json).unwrap();
    let m = read_manifest(t.path());
    (t, m)
}

#[test]
fn reads_manifest() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("_locales/ko")).unwrap();
    std::fs::write(t.path().join("_locales/ko/messages.json"), r#"{"NAME":{"message":"확장"}}"#).unwrap();
    std::fs::write(t.path().join("i32.png"), "x").unwrap();
    std::fs::write(
        t.path().join("manifest.json"),
        "\u{feff}{\"manifest_version\":3,\"name\":\"__MSG_name__\",\"version\":\"1.2\",\"default_locale\":\"en\",\
         \"action\":{\"default_popup\":\"/p/popup.html\"},\"options_ui\":{\"page\":\"o.html\"},\
         \"icons\":{\"16\":\"i16.png\",\"128\":\"i128.png\",\"32\":\"i32.png\"},\
         \"permissions\":[\"tabs\",\"storage\"],\"host_permissions\":[\"*://*/*\"]}",
    )
    .unwrap();
    let m = read_manifest(t.path()).unwrap();
    assert_eq!((m.name.as_str(), m.version.as_str()), ("확장", "1.2"));
    assert_eq!(m.popup.as_deref(), Some("p/popup.html"));
    assert_eq!(m.options.as_deref(), Some("o.html"));
    assert_eq!(m.icon.as_deref(), Some("i32.png"));
    assert_eq!(m.can.len(), 2);
    assert!(m.can[0].starts_with("모든 사이트"));
}

#[test]
fn some_sites_are_named() {
    let (_t, m) = manifest(r#"{"manifest_version":3,"name":"a","content_scripts":[{"matches":["https://*.youtube.com/*","https://www.youtube.com/embed/*"]}]}"#);
    assert_eq!(m.unwrap().can, ["www.youtube.com, youtube.com의 내용을 읽고 바꿀 수 있습니다"]);
}

#[test]
fn firefox_only_is_refused() {
    let (_t, m) = manifest(r#"{"manifest_version":3,"name":"a","background":{"scripts":["b.js"]}}"#);
    assert!(m.unwrap_err().contains("Firefox"));
}

#[test]
fn icon_outside_the_folder_is_ignored() {
    let (t, _) = manifest(r#"{"name":"a"}"#);
    std::fs::write(t.path().parent().unwrap().join("axnox-out.png"), "x").unwrap();
    assert!(safe_file(t.path(), "../axnox-out.png").is_none());
    let _ = std::fs::remove_file(t.path().parent().unwrap().join("axnox-out.png"));
}

#[test]
fn id_is_pinned_once() {
    let (t, _) = manifest(r#"{"name":"a"}"#);
    let read = || std::fs::read_to_string(t.path().join("manifest.json")).unwrap();
    pin_id(t.path(), "x").unwrap();
    let a = read();
    assert!(a.contains("\"key\""));
    pin_id(t.path(), "y").unwrap();
    assert_eq!(a, read());
}

#[test]
fn list_replaces_same_id_and_sweeps_old_folders() {
    let t = tempfile::tempdir().unwrap();
    let rec = |id: &str, dir: &str| Record {
        id: id.into(), key: None, tag: String::new(), name: id.into(), version: "1".into(),
        dir: t.path().join(dir).join("ext"), on: true, popup: None, options: None, icon: None,
    };
    for d in ["old/ext", "new/ext"] {
        std::fs::create_dir_all(t.path().join(d)).unwrap();
    }
    let mut l = List::default();
    l.put(rec("a", "old"));
    l.put(rec("a", "new"));
    assert_eq!(l.items.len(), 1);
    sweep(t.path(), &l);
    assert!(!t.path().join("old").exists() && t.path().join("new/ext").exists());
}

/// Asks the real store (nothing is downloaded): `cargo test --test extensions -- --ignored`
#[test]
#[ignore]
fn live_store_has_every_recommended_one() {
    for e in CATALOG {
        let out = std::process::Command::new("curl").args(["-sf", &store_check(e.id, "140.0.0.0")]).output().unwrap();
        let r = read_check(&String::from_utf8_lossy(&out.stdout)).unwrap_or_else(|| panic!("{}: not found", e.name));
        println!("{} {}", e.name, r.version);
    }
}

#[test]
fn records_follow_a_moved_data_folder() {
    use lepton::extensions::{List, Record};
    let t = tempfile::tempdir().unwrap();
    let new_root = t.path().join("Lutra").join("extensions");
    std::fs::create_dir_all(new_root.join("123").join("ext")).unwrap();
    let mut list = List::default();
    list.put(Record {
        id: "a".into(),
        dir: t.path().join("AxNox Browser").join("extensions").join("123").join("ext"),
        ..Record::default()
    });
    list.put(Record { id: "gone".into(), dir: t.path().join("nowhere").join("extensions").join("9"), ..Record::default() });
    assert_eq!(list.relocate(&new_root), vec!["a".to_string()]);
    assert_eq!(list.get("a").unwrap().dir, new_root.join("123").join("ext"));
    assert!(list.relocate(&new_root).is_empty(), "nothing moves twice");
}

#[test]
fn a_store_install_is_told_from_an_ordinary_download() {
    let page = store_page(UBOL);
    let crx = "application/x-chrome-extension";
    assert!(is_store_install(crx, &page));
    assert!(!is_store_install("application/zip", &page));
    assert!(!is_store_install(crx, "https://example.com/x"));
    assert!(!is_store_install(crx, STORE));
}
