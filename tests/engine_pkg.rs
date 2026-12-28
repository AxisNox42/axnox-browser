use lepton::engine_pkg::*;
use lepton::extensions::file_sha256;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const V: &str = "158.0.7";

/// A fresh folder per test, removed when dropped.
struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Tmp {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("lepton-engine-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn engine_files(prefix: &str) -> Vec<(String, String)> {
    ["libcef.dll", "resources.pak", "icudtl.dat", "v8_context_snapshot.bin", "locales/ko.pak", "locales/en-US.pak"]
        .iter()
        .map(|f| (format!("{prefix}{f}"), format!("body of {f}")))
        .collect()
}

fn write_zip(path: &Path, files: &[(String, String)]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body) in files {
        z.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

fn manifest_for(zip: &Path) -> Manifest {
    Manifest {
        version: V.into(),
        url: "http://127.0.0.1/x.zip".into(),
        sha256: file_sha256(zip).unwrap(),
        size: std::fs::metadata(zip).unwrap().len(),
    }
}

#[test]
fn builtin_manifest_reads() {
    let m = builtin();
    assert_eq!(base(&m.version), V);
    assert!(m.url.ends_with(&format!("lepton-engine-{}-win-x64.zip", m.version)));
}

#[test]
fn paths() {
    let r = Path::new("R");
    assert_eq!(dir(r, V), r.join(V));
    assert_eq!(part_path(r, V), r.join(format!("{V}.zip.part")));
}

#[test]
fn verify_checks_hash_and_size() {
    let t = Tmp::new();
    let zip = part_path(&t.0, V);
    write_zip(&zip, &engine_files(""));
    let good = manifest_for(&zip);
    assert_eq!(verify(&zip, &good), Ok(()));
    // hash compares case-insensitively; unknown size is not checked
    assert_eq!(verify(&zip, &Manifest { sha256: good.sha256.to_uppercase(), size: 0, ..good.clone() }), Ok(()));

    let bad_hash = Manifest { sha256: "0".repeat(64), ..good.clone() };
    assert!(verify(&zip, &bad_hash).unwrap_err().contains("SHA-256"));
    let bad_size = Manifest { size: good.size + 1, ..good.clone() };
    assert!(verify(&zip, &bad_size).unwrap_err().contains("크기"));
    let unpublished = Manifest { sha256: String::new(), ..good.clone() };
    assert_eq!(verify(&zip, &unpublished), Err("engine not published".into()));
    assert!(verify(&t.0.join("nope.zip"), &good).is_err());
}

fn installs(prefix: &str) {
    let t = Tmp::new();
    let root = t.0.join("Engine");
    std::fs::create_dir_all(&root).unwrap();
    let zip = part_path(&root, V);
    write_zip(&zip, &engine_files(prefix));
    assert!(!is_ready(&root, V));
    install(&zip, &root, V).unwrap();
    assert!(is_ready(&root, V));
    let d = dir(&root, V);
    assert_eq!(std::fs::read_to_string(d.join("libcef.dll")).unwrap(), "body of libcef.dll");
    assert!(d.join("locales/ko.pak").is_file());
    assert!(!zip.exists(), "zip is deleted");
    assert!(!root.join(format!("{V}.partial")).exists());
}

#[test]
fn install_flat_zip() {
    installs("");
}

#[test]
fn install_zip_with_one_top_folder() {
    installs("lepton-engine-158.0.7/");
}

#[test]
fn install_replaces_a_broken_version_folder() {
    let t = Tmp::new();
    let root = t.0.clone();
    std::fs::create_dir_all(dir(&root, V)).unwrap();
    std::fs::write(dir(&root, V).join("junk"), "x").unwrap();
    std::fs::create_dir_all(root.join(format!("{V}.partial"))).unwrap(); // stale unpack
    let zip = part_path(&root, V);
    write_zip(&zip, &engine_files(""));
    install(&zip, &root, V).unwrap();
    assert!(is_ready(&root, V));
    assert!(!dir(&root, V).join("junk").exists());
}

#[test]
fn missing_file_fails_and_leaves_nothing_ready() {
    for drop in ["resources.pak", "locales/"] {
        let t = Tmp::new();
        let root = t.0.clone();
        let zip = part_path(&root, V);
        let files: Vec<_> = engine_files("").into_iter().filter(|(n, _)| !n.starts_with(drop)).collect();
        write_zip(&zip, &files);
        let err = install(&zip, &root, V).unwrap_err();
        assert!(err.contains(drop.trim_end_matches('/')), "{err}");
        assert!(!is_ready(&root, V));
        assert!(!dir(&root, V).exists());
        assert!(!root.join(format!("{V}.partial")).exists());
        assert!(zip.exists(), "a failed install keeps the zip");
    }
}

#[test]
fn zip_slip_is_rejected() {
    let t = Tmp::new();
    let root = t.0.join("Engine");
    std::fs::create_dir_all(&root).unwrap();
    let zip = part_path(&root, V);
    let mut files = engine_files("");
    files.push(("../escaped.txt".into(), "evil".into()));
    write_zip(&zip, &files);
    assert!(install(&zip, &root, V).unwrap_err().contains("안전"));
    assert!(!t.0.join("escaped.txt").exists());
    assert!(!is_ready(&root, V));
}

#[test]
fn not_a_zip_and_bad_version_fail() {
    let t = Tmp::new();
    let zip = part_path(&t.0, V);
    std::fs::write(&zip, "not a zip").unwrap();
    assert!(install(&zip, &t.0, V).is_err());
    assert!(install(&zip, &t.0, "../x").is_err());
    assert!(install(&zip, &t.0, "").is_err());
}

#[test]
fn is_ready_needs_the_right_marker_and_libcef() {
    let t = Tmp::new();
    let d = dir(&t.0, V);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("libcef.dll"), "x").unwrap();
    assert!(!is_ready(&t.0, V));
    std::fs::write(d.join(".complete"), "157.0.1").unwrap();
    assert!(!is_ready(&t.0, V));
    std::fs::write(d.join(".complete"), V).unwrap();
    assert!(is_ready(&t.0, V));
    std::fs::remove_file(d.join("libcef.dll")).unwrap();
    assert!(!is_ready(&t.0, V));
}

#[test]
fn cleanup_keeps_only_the_current_version() {
    let t = Tmp::new();
    let r = &t.0;
    for d in [V, "157.0.1", "157.0.1.partial", "158.0.7.partial", "notes", "Cache"] {
        std::fs::create_dir_all(r.join(d)).unwrap();
        std::fs::write(r.join(d).join("f"), "x").unwrap();
    }
    for f in ["157.0.1.zip.part", "158.0.7.zip.part", "readme.txt"] {
        std::fs::write(r.join(f), "x").unwrap();
    }
    cleanup_old(r, V);
    let mut left: Vec<String> =
        std::fs::read_dir(r).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["158.0.7", "158.0.7.partial", "158.0.7.zip.part", "Cache", "notes", "readme.txt"]);
    cleanup_old(&r.join("missing"), V); // no folder: nothing happens
}

#[test]
fn retry_schedule() {
    assert_eq!(retry_delay(0), Some(Duration::from_secs(10)));
    assert_eq!(retry_delay(1), Some(Duration::from_secs(60)));
    assert_eq!(retry_delay(2), Some(Duration::from_secs(300)));
    assert_eq!(retry_delay(3), None);
}

#[test]
fn labels_and_percent() {
    let dl = |got, total| State::Downloading { got, total };
    assert_eq!(dl(42, 100).label(), "엔진 받는 중 42%");
    assert_eq!(dl(42, 100).percent(), Some(42));
    assert_eq!(dl(200, 100).percent(), Some(100));
    assert_eq!(dl(3 * 1_048_576, 0).percent(), None);
    assert_eq!(dl(3 * 1_048_576, 0).label(), "엔진 받는 중 3.0MB");
    assert_eq!(State::Missing.label(), "엔진 없음");
    assert_eq!(State::Missing.percent(), None);
    assert_eq!(State::Verifying.label(), "엔진 확인 중");
    assert_eq!(State::Unpacking.label(), "엔진 푸는 중");
    assert_eq!(State::Ready.label(), "엔진 준비됨");
    assert_eq!(State::Ready.percent(), Some(100));
    assert_eq!(State::Failed("끊김".into()).label(), "엔진 받기 실패: 끊김");
}

#[test]
fn env_overrides_root_and_url() {
    // the only test that reads or sets these variables
    let m = builtin();
    std::env::set_var(ROOT_ENV, "D:/scratch/engine");
    std::env::set_var(URL_ENV, "http://127.0.0.1:8123/e.zip");
    assert_eq!(root(), PathBuf::from("D:/scratch/engine"));
    assert_eq!(url(&m), "http://127.0.0.1:8123/e.zip");
    std::env::remove_var(ROOT_ENV);
    std::env::remove_var(URL_ENV);
    // (an old name's folder on a PC where the app has not moved it yet)
    assert_eq!(root().file_name().unwrap(), "Engine");
    #[cfg(windows)]
    assert_eq!(root().parent().unwrap(), lepton::store::app_dir(Path::new(&std::env::var_os("LOCALAPPDATA").unwrap())));
    assert_eq!(url(&m), m.url);
}

fn make_ready(root: &Path, v: &str) {
    let d = dir(root, v);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("libcef.dll"), "x").unwrap();
    std::fs::write(d.join(".complete"), v).unwrap();
}

#[test]
fn base_drops_the_build_name() {
    assert_eq!(base("158.0.7-codecs"), "158.0.7");
    assert_eq!(base("158.0.7+g8900448"), "158.0.7");
    assert_eq!(base("158.0.7"), "158.0.7");
}

#[test]
fn usable_prefers_the_wanted_engine_then_the_same_cef_release() {
    let t = Tmp::new();
    let r = &t.0;
    assert_eq!(usable(r, "158.0.7-codecs"), None);
    make_ready(r, "157.0.1"); // another CEF release: never
    assert_eq!(usable(r, "158.0.7-codecs"), None);
    make_ready(r, "158.0.7"); // the engine before the rebuild: until the new one is there
    std::fs::create_dir_all(r.join("158.0.7-codecs.partial")).unwrap();
    assert_eq!(usable(r, "158.0.7-codecs").as_deref(), Some("158.0.7"));
    make_ready(r, "158.0.7-codecs");
    assert_eq!(usable(r, "158.0.7-codecs").as_deref(), Some("158.0.7-codecs"));
    assert_eq!(usable(&r.join("missing"), "158.0.7"), None);
}
