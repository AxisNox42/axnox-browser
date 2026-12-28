//! The downloadable browser engine (CEF): where it lives, how a downloaded zip is checked and
//! unpacked, and the state the app shows while it comes. No threads and no network here: the app
//! (`app/src/engine_fetch.rs`) downloads to [`part_path`], then calls [`verify`] and [`install`].
//!
//! Layout under [`root`]:
//! ```text
//! <version>\            ready engine (libcef.dll, *.pak, locales\, .complete = version)
//! <version>.partial\    being unpacked; never used
//! <version>.zip.part    being downloaded (resumed with curl -C -)
//! ```
use crate::extensions::file_sha256;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Which engine this build runs on and where to get it (`engine.json`, built in).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub url: String,
    /// Lowercase hex. Empty until the packaging script published the engine.
    #[serde(default)]
    pub sha256: String,
    /// Zip size in bytes; 0 = unknown (not checked).
    #[serde(default)]
    pub size: u64,
}

/// The manifest built into this app.
pub fn builtin() -> Manifest {
    serde_json::from_str(include_str!("../engine.json")).expect("engine.json is valid")
}

/// Test override for the engine folder, so smoke runs never touch the real one.
pub const ROOT_ENV: &str = "LEPTON_ENGINE_ROOT";
/// Test override for the download address (a local server).
pub const URL_ENV: &str = "LEPTON_ENGINE_URL";

/// Marker written last into a fully unpacked engine; its content is the version.
pub const COMPLETE: &str = ".complete";
/// Files the engine cannot start without (besides a non-empty `locales` folder).
pub const REQUIRED: [&str; 4] = ["libcef.dll", "resources.pak", "icudtl.dat", "v8_context_snapshot.bin"];
/// Unpacked size limit: the real engine is about 350 MB; the sizes in a zip can lie.
const UNPACKED_MAX: u64 = 2 << 30;

fn env_set(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// `%LOCALAPPDATA%\Lutra\Engine` (or [`ROOT_ENV`]). Local, not roaming: 350 MB of binaries.
pub fn root() -> PathBuf {
    if let Some(r) = env_set(ROOT_ENV) {
        return PathBuf::from(r);
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = crate::store::data_dir().and_then(|d| d.parent().map(Path::to_path_buf));
    // (the old name's folder while it could not be moved: a new one here would stop the move for good)
    crate::store::app_dir(&base.unwrap_or_else(std::env::temp_dir)).join("Engine")
}

/// Where to download from: [`URL_ENV`] when set, else the manifest's address.
pub fn url(m: &Manifest) -> String {
    env_set(URL_ENV).unwrap_or_else(|| m.url.clone())
}

/// The ready engine folder of `version`.
pub fn dir(root: &Path, version: &str) -> PathBuf {
    root.join(version)
}

/// The download in progress (kept between runs so curl can resume it).
pub fn part_path(root: &Path, version: &str) -> PathBuf {
    root.join(format!("{version}.zip.part"))
}

fn partial_path(root: &Path, version: &str) -> PathBuf {
    root.join(format!("{version}.partial"))
}

/// True when `version` was fully unpacked: `.complete` says so and libcef.dll is there.
pub fn is_ready(root: &Path, version: &str) -> bool {
    let d = dir(root, version);
    let marked = std::fs::read_to_string(d.join(COMPLETE)).is_ok_and(|s| s.trim() == version);
    marked && d.join("libcef.dll").is_file()
}

/// The CEF release a version is built from: `158.0.7-codecs` → `158.0.7`. Engines with the same
/// base share the app's ABI (same CEF headers), only their build options differ.
pub fn base(version: &str) -> &str {
    version.split(['-', '+']).next().unwrap_or(version)
}

/// The engine to run: `want` when it is ready, else an already unpacked engine of the same CEF
/// release (the one before an engine rebuild), used until `want` is downloaded. Never a
/// different CEF release: the app is compiled against one.
pub fn usable(root: &Path, want: &str) -> Option<String> {
    if is_ready(root, want) {
        return Some(want.to_string());
    }
    let mut same: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_version(n) && base(n) == base(want) && is_ready(root, n))
        .collect();
    same.sort();
    same.pop()
}

/// A version is used as a folder name: digits first, no separators or `..`.
fn is_version(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit())
        && !s.contains("..")
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

// ---- checking and unpacking ----

/// Checks a downloaded zip against the manifest: size (when known), then SHA-256.
pub fn verify(zip_path: &Path, m: &Manifest) -> Result<(), String> {
    if m.sha256.trim().is_empty() {
        return Err("engine not published".into());
    }
    let len = std::fs::metadata(zip_path).map_err(|e| format!("엔진 파일을 열지 못했습니다: {e}"))?.len();
    if m.size > 0 && len != m.size {
        return Err(format!("엔진 파일 크기가 다릅니다 ({len} / {} 바이트)", m.size));
    }
    let got = file_sha256(zip_path).map_err(|e| format!("엔진 파일을 읽지 못했습니다: {e}"))?;
    if !got.eq_ignore_ascii_case(m.sha256.trim()) {
        return Err("엔진 파일이 손상되었습니다 (SHA-256 불일치)".into());
    }
    Ok(())
}

/// Unpacks a verified zip into `root\<version>`: first into `<version>.partial`, checks the
/// files, writes `.complete`, then renames — so a half-unpacked engine is never used.
/// The zip's files may sit at its top or inside one top folder. Deletes the zip when done.
pub fn install(zip_path: &Path, root: &Path, version: &str) -> Result<(), String> {
    if !is_version(version) {
        return Err(format!("엔진 버전 이름이 올바르지 않습니다: {version}"));
    }
    let partial = partial_path(root, version);
    remove_any(&partial);
    let done = unpack_into(zip_path, &partial).and_then(|()| finish(root, version, &partial));
    remove_any(&partial);
    done?;
    let _ = std::fs::remove_file(zip_path);
    Ok(())
}

/// Checks the unpacked files, marks them complete and moves them to the version folder.
fn finish(root: &Path, version: &str, partial: &Path) -> Result<(), String> {
    let content = content_dir(partial).ok_or("엔진 파일이 빠져 있습니다")?;
    if let Some(missing) = missing_file(&content) {
        return Err(format!("엔진 파일이 빠져 있습니다: {missing}"));
    }
    std::fs::write(content.join(COMPLETE), version).map_err(|e| format!("엔진을 기록하지 못했습니다: {e}"))?;
    let target = dir(root, version);
    if target.exists() {
        // ready already (another run won the race) or a broken leftover
        if is_ready(root, version) {
            return Ok(());
        }
        remove_any(&target);
    }
    std::fs::rename(&content, &target).map_err(|e| format!("엔진 폴더를 옮기지 못했습니다: {e}"))
}

fn unpack_into(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("엔진 압축을 풀지 못했습니다: {e}");
    let file = std::fs::File::open(zip_path).map_err(|e| bad(&e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "엔진 파일이 zip이 아닙니다".to_string())?;
    std::fs::create_dir_all(dest).map_err(|e| bad(&e))?;
    let mut left = UNPACKED_MAX;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| bad(&e))?;
        let Some(rel) = f.enclosed_name() else { return Err("엔진 압축 파일 안의 경로가 안전하지 않습니다".into()) };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| bad(&e))?;
            continue;
        }
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| bad(&e))?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| bad(&e))?;
        // counted as it comes out: the sizes written in a zip can lie
        let n = std::io::copy(&mut (&mut f).take(left + 1), &mut w).map_err(|e| bad(&e))?;
        if n > left {
            return Err("엔진 압축을 푼 크기가 너무 큽니다".into());
        }
        left -= n;
    }
    Ok(())
}

/// The folder holding libcef.dll: `dir` itself, or its only subfolder.
fn content_dir(dir: &Path) -> Option<PathBuf> {
    if dir.join("libcef.dll").is_file() {
        return Some(dir.to_path_buf());
    }
    let mut subs = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let one = subs.next()?;
    subs.next().is_none().then_some(one)
}

fn missing_file(dir: &Path) -> Option<String> {
    if let Some(f) = REQUIRED.iter().find(|f| !dir.join(f).is_file()) {
        return Some(f.to_string());
    }
    let locales = std::fs::read_dir(dir.join("locales")).ok().and_then(|mut r| r.next());
    locales.is_none().then(|| "locales".into())
}

// ---- cleaning ----

/// Removes other engine versions, unpack leftovers and downloads of other versions. Only
/// names this module makes are touched (version folders, `.partial`, `.zip.part`), so a wrong
/// [`ROOT_ENV`] cannot wipe unrelated files. Call it once `keep_version` is ready.
pub fn cleanup_old(root: &Path, keep_version: &str) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if is_stale(&name, keep_version) {
            remove_any(&e.path());
        }
    }
}

fn is_stale(name: &str, keep: &str) -> bool {
    let version = name
        .strip_suffix(".partial")
        .or_else(|| name.strip_suffix(".zip.part"))
        .unwrap_or(name);
    is_version(version) && version != keep
}

/// Removes a file, folder or link (a link only, never what it points to).
fn remove_any(p: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return };
    let _ = if meta.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p).or_else(|_| std::fs::remove_dir(p))
    };
}

// ---- state and retries ----

/// Where the engine is, as shown in the notice bar and the settings card.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Missing,
    /// `total` 0 = size unknown.
    Downloading { got: u64, total: u64 },
    Verifying,
    Unpacking,
    Ready,
    Failed(String),
}

impl State {
    /// Progress 0..=100, when there is one to show.
    pub fn percent(&self) -> Option<u8> {
        match self {
            State::Downloading { got, total } if *total > 0 => Some((got.min(total) * 100 / total) as u8),
            State::Verifying | State::Unpacking | State::Ready => Some(100),
            _ => None,
        }
    }

    /// Short Korean text for the UI.
    pub fn label(&self) -> String {
        match self {
            State::Missing => "엔진 없음".into(),
            State::Downloading { got, .. } => match self.percent() {
                Some(p) => format!("엔진 받는 중 {p}%"),
                None => format!("엔진 받는 중 {:.1}MB", *got as f64 / 1_048_576.0),
            },
            State::Verifying => "엔진 확인 중".into(),
            State::Unpacking => "엔진 푸는 중".into(),
            State::Ready => "엔진 준비됨".into(),
            State::Failed(why) => format!("엔진 받기 실패: {why}"),
        }
    }
}

/// Wait before retry number `attempt` (0 = the first retry after the first failure):
/// 10 s, 1 min, 5 min, then `None` = give up until the user asks or the next start.
pub fn retry_delay(attempt: u32) -> Option<Duration> {
    [10, 60, 300].get(attempt as usize).map(|s| Duration::from_secs(*s))
}
