//! Browser extensions: the Chrome Web Store, reading a manifest, unpacking, and the record of
//! what is installed.
//!
//! The store is asked where the newest file of an extension is (its update service, the one
//! browsers use), and the file is checked before use. Others come from a file the user has.
use crate::tuning::{EXT_CRX_HEAD_MAX, EXT_FILES_MAX, EXT_UNPACKED_MAX};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

pub const STORE: &str = "https://chromewebstore.google.com/";
const STORE_FILES: &str = "https://clients2.googleusercontent.com/crx/blobs/";

/// A recommended extension.
pub struct Entry {
    /// The store's id.
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
}

pub const CATALOG: &[Entry] = &[
    Entry { id: "ddkjiahejlhfcafbddmgiahcphecmpfh", name: "uBlock Origin Lite", about: "광고와 추적기를 막습니다" },
    Entry { id: "eimadpbcbfnmbkopoojfekhnkhdbieeh", name: "Dark Reader", about: "어느 사이트든 어두운 화면으로 바꿉니다" },
    Entry { id: "mnjggcdmjocbbbhaepdhchncahnbgone", name: "SponsorBlock", about: "YouTube 영상 속 협찬 구간을 건너뜁니다" },
    Entry { id: "clngdbkpkpeebahjckkjfobafhncgmne", name: "Stylus", about: "사이트 모양을 내 취향대로 바꿉니다" },
    Entry { id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden", about: "비밀번호를 보관하고 채워 줍니다" },
];

/// Is it a store id: 32 letters from a to p?
pub fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The extension a page of the store is about.
pub fn store_id(url: &str) -> Option<&str> {
    let path = url.strip_prefix(STORE)?.split(['?', '#']).next()?;
    path.strip_prefix("detail/")?.split('/').find(|s| is_id(s))
}

/// A download (its type, the page it came from) that is the store's own install at work.
pub fn is_store_install(mime: &str, page: &str) -> bool {
    mime == "application/x-chrome-extension" && store_id(page).is_some()
}

pub fn store_page(id: &str) -> String {
    format!("{STORE}detail/{id}")
}

/// Where the store tells of the newest file; `engine` is the Chromium version it must run on.
pub fn store_check(id: &str, engine: &str) -> String {
    let engine: String = engine.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    format!("https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion={engine}&acceptformat=crx3&x=id%3D{id}%26uc")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
    /// Lowercase hex.
    pub sha256: String,
}

/// Reads the store's answer. Only its own file server, with a checksum, counts.
pub fn read_check(xml: &str) -> Option<Release> {
    let tag = xml.split("<updatecheck ").nth(1)?.split('>').next()?;
    let get = |k: &str| tag.split_once(&format!("{k}=\"")).and_then(|(_, r)| r.split('"').next());
    let (version, url, sha) = (get("version")?, get("codebase")?, get("hash_sha256")?);
    let ok = url.starts_with(STORE_FILES) && sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| Release { version: version.into(), url: url.into(), sha256: sha.to_ascii_lowercase() })
}

/// The public key in a .crx (version 3) that makes the id `id`, as a manifest's `key`.
pub fn crx_key(mut crx: impl Read, id: &str) -> Option<String> {
    let mut head = [0u8; 12];
    crx.read_exact(&mut head).ok()?;
    let n = u32::from_le_bytes(head[8..12].try_into().ok()?);
    if &head[..4] != b"Cr24" || head[4] != 3 || n > EXT_CRX_HEAD_MAX {
        return None;
    }
    let mut body = vec![0u8; n as usize];
    crx.read_exact(&mut body).ok()?;
    // proofs (RSA: 2, ECDSA: 3), each with its key as field 1
    let proofs = fields(&body).into_iter().filter(|(f, _)| matches!(f, 2 | 3));
    proofs.flat_map(|(_, p)| fields(p)).filter(|(f, _)| *f == 1).find(|(_, k)| id_of_key(k) == id).map(|(_, k)| base64(k))
}

fn id_of_key(key: &[u8]) -> String {
    Sha256::digest(key)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// The byte-string fields of a protobuf message.
fn fields(mut m: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(m: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (b, rest) = m.split_first()?;
            *m = rest;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = vec![];
    while !m.is_empty() {
        let Some(tag) = varint(&mut m) else { break };
        let Some(n) = varint(&mut m).filter(|_| tag & 7 == 2) else { break };
        let Some((v, rest)) = usize::try_from(n).ok().and_then(|n| m.split_at_checked(n)) else { break };
        out.push((tag >> 3, v));
        m = rest;
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

// ---- unpacking ----

/// Unpacks a .zip or .crx (a zip with a header in front) into the new folder `dest` and gives the
/// folder that holds `manifest.json` (`dest`, or the one folder in it).
pub fn unpack(file: impl Read + Seek, dest: &Path) -> Result<PathBuf, String> {
    let bad = |e: &dyn std::fmt::Display| format!("압축을 풀지 못했습니다: {e}");
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "확장 프로그램 파일(.zip, .crx)이 아닙니다".to_string())?;
    if zip.len() > EXT_FILES_MAX {
        return Err("파일이 너무 많습니다".into());
    }
    std::fs::create_dir_all(dest).map_err(|e| bad(&e))?;
    let mut left = EXT_UNPACKED_MAX;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| bad(&e))?;
        let Some(rel) = f.enclosed_name() else { return Err("압축 파일 안의 경로가 안전하지 않습니다".into()) };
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
            return Err("압축을 푼 크기가 너무 큽니다".into());
        }
        left -= n;
    }
    find_manifest(dest).ok_or_else(|| "manifest.json이 없습니다. 확장 프로그램 파일이 맞는지 확인하세요".into())
}

fn find_manifest(dir: &Path) -> Option<PathBuf> {
    let has = |d: &Path| d.join("manifest.json").is_file();
    if has(dir) {
        return Some(dir.to_path_buf());
    }
    let mut subs = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| has(p));
    let one = subs.next()?;
    subs.next().is_none().then_some(one)
}

// ---- manifest ----

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub popup: Option<String>,
    pub options: Option<String>,
    pub icon: Option<String>,
    /// What it may do, in words.
    pub can: Vec<String>,
}

fn read_json(path: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()
}

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let m = read_json(&dir.join("manifest.json")).ok_or("manifest.json을 읽지 못했습니다")?;
    // background.scripts in version 3 is Firefox only
    let v3 = m["manifest_version"].as_u64() == Some(3);
    if v3 && m["background"]["scripts"].is_array() && !m["background"]["service_worker"].is_string() {
        return Err("Firefox용 확장 프로그램입니다. Chrome·Edge용 파일이 필요합니다".into());
    }
    let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(String::from);
    // pages are given as paths; a leading slash means the same
    let page = |v: &Value| text(v).map(|s| s.trim_start_matches("./").trim_start_matches('/').to_string());
    let action = ["action", "browser_action", "page_action"].iter().map(|k| &m[*k]).find(|v| v.is_object()).unwrap_or(&Value::Null);
    let name = text(&m["name"]).map(|n| localized(&n, dir, &m)).ok_or("이름이 없는 확장 프로그램입니다")?;
    Ok(Manifest {
        name,
        version: text(&m["version"]).unwrap_or_default(),
        popup: page(&action["default_popup"]),
        options: page(&m["options_ui"]["page"]).or_else(|| page(&m["options_page"])),
        icon: best_icon(&m["icons"]).or_else(|| best_icon(&action["default_icon"])).filter(|i| safe_file(dir, i).is_some()),
        can: permissions(&m),
    })
}

/// The icon closest above 32 px.
fn best_icon(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.trim_start_matches('/').into());
    }
    let mut all: Vec<(u32, &str)> = v.as_object()?.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?))).collect();
    all.sort();
    let best = all.iter().find(|(n, _)| *n >= 32).or(all.last())?;
    Some(best.1.trim_start_matches("./").trim_start_matches('/').into())
}

/// A file of the extension, never outside its folder.
pub fn safe_file(dir: &Path, rel: &str) -> Option<PathBuf> {
    let root = dir.canonicalize().ok()?;
    let p = dir.join(rel).canonicalize().ok()?;
    (p.starts_with(&root) && p.is_file()).then_some(p)
}

/// `__MSG_key__` from `_locales`: Korean, then the extension's own language, then English.
fn localized(s: &str, dir: &Path, m: &Value) -> String {
    let Some(key) = s.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) else { return s.into() };
    let own = m["default_locale"].as_str().unwrap_or("en");
    ["ko", own, "en"]
        .iter()
        .filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .find_map(|l| {
            let all = read_json(&dir.join("_locales").join(l).join("messages.json"))?;
            let o = all.as_object()?;
            let (_, v) = o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
            v["message"].as_str().map(String::from)
        })
        .unwrap_or_else(|| key.into())
}

fn permissions(m: &Value) -> Vec<String> {
    let list = |k: &str| m[k].as_array().into_iter().flatten().filter_map(Value::as_str);
    let scripts = m["content_scripts"].as_array().into_iter().flatten();
    let mut hosts: Vec<&str> = list("host_permissions").collect();
    hosts.extend(list("permissions").filter(|p| p.contains("://") || *p == "<all_urls>"));
    hosts.extend(scripts.flat_map(|s| s["matches"].as_array().into_iter().flatten()).filter_map(Value::as_str));
    let mut out: Vec<String> = vec![];
    let mut say = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    let everywhere = |h: &str| h == "<all_urls>" || h.split_once("://").is_some_and(|(_, r)| r.starts_with("*/") || r == "*");
    if hosts.iter().any(|h| everywhere(h)) {
        say("모든 사이트의 내용을 읽고 바꿀 수 있습니다".into());
    } else if !hosts.is_empty() {
        let mut names: Vec<&str> = hosts
            .iter()
            .filter_map(|h| h.split_once("://").and_then(|(_, r)| r.split('/').next()))
            .map(|h| h.trim_start_matches("*."))
            .collect();
        names.sort();
        names.dedup();
        let more = names.len().saturating_sub(3);
        let shown = names.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        let tail = if more > 0 { format!(" 외 {more}곳") } else { String::new() };
        say(format!("{shown}{tail}의 내용을 읽고 바꿀 수 있습니다"));
    }
    for p in list("permissions") {
        let words = match p {
            "tabs" => "열린 탭의 주소와 제목을 볼 수 있습니다",
            "activeTab" | "scripting" => "보고 있는 페이지를 바꿀 수 있습니다",
            "history" => "방문 기록을 보고 바꿀 수 있습니다",
            "cookies" => "쿠키(로그인 정보)를 보고 바꿀 수 있습니다",
            "bookmarks" => "즐겨찾기를 보고 바꿀 수 있습니다",
            "downloads" => "다운로드를 관리할 수 있습니다",
            "clipboardRead" => "클립보드를 읽을 수 있습니다",
            "clipboardWrite" => "클립보드에 쓸 수 있습니다",
            "declarativeNetRequest" | "declarativeNetRequestWithHostAccess" => "페이지의 요청을 막거나 바꿀 수 있습니다",
            "webRequest" | "webRequestBlocking" => "페이지가 주고받는 요청을 볼 수 있습니다",
            "nativeMessaging" => "이 컴퓨터의 다른 프로그램과 통신할 수 있습니다",
            "management" => "다른 확장 프로그램을 관리할 수 있습니다",
            "proxy" => "인터넷 연결 경로(프록시)를 바꿀 수 있습니다",
            "privacy" => "개인정보 설정을 바꿀 수 있습니다",
            "geolocation" => "위치를 알 수 있습니다",
            "debugger" => "페이지를 디버거로 조작할 수 있습니다",
            "notifications" => "알림을 띄울 수 있습니다",
            "webNavigation" => "어떤 페이지로 이동하는지 볼 수 있습니다",
            _ => continue,
        };
        say(words.into());
    }
    out
}

/// Gives the extension a fixed id: without a `key` the engine makes the id from the folder, and
/// an update (a new folder) would lose the extension's own settings.
pub fn pin_id(dir: &Path, seed: &str) -> Result<(), String> {
    let file = dir.join("manifest.json");
    let mut m = read_json(&file).ok_or("manifest.json을 읽지 못했습니다")?;
    let o = m.as_object_mut().ok_or("manifest.json을 읽지 못했습니다")?;
    if o.get("key").is_some_and(Value::is_string) {
        return Ok(());
    }
    // the seed keeps the AxNox Browser name: changing it would change the ids of extensions already added
    o.insert("key".into(), base64(&Sha256::digest(format!("AxNox Browser/{seed}"))).into());
    write_manifest(&file, &m)
}

/// The id Chromium gives an unpacked extension whose manifest has a `key`: the first 16 bytes
/// of the SHA-256 of the key, each hex digit written as `a`..`p`.
pub fn id_from_key(key: &str) -> Option<String> {
    let der = unbase64(key)?;
    let h = Sha256::digest(&der);
    Some(h[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect())
}

/// The id of the unpacked extension in `dir` (its manifest must have a `key`).
pub fn manifest_id(dir: &Path) -> Option<String> {
    id_from_key(read_json(&dir.join("manifest.json"))?.get("key")?.as_str()?)
}

/// Base64 (standard alphabet) to bytes; None on bad input.
pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let take = chunk.len().saturating_sub(1);
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    Some(out)
}

/// Gives an unpacked store extension the id it has there.
pub fn pin_key(dir: &Path, key: &str) -> Result<(), String> {
    let file = dir.join("manifest.json");
    let mut m = read_json(&file).ok_or("manifest.json을 읽지 못했습니다")?;
    m.as_object_mut().ok_or("manifest.json을 읽지 못했습니다")?.insert("key".into(), key.into());
    // the store's own signatures, which the engine does not want in an unpacked one
    let _ = std::fs::remove_dir_all(dir.join("_metadata"));
    write_manifest(&file, &m)
}

fn write_manifest(file: &Path, m: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| format!("확장 프로그램을 저장하지 못했습니다: {e}"))
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

// ---- what is installed ----

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The engine's id (also the folder name).
    pub id: String,
    /// Its id in the store; None: from the user's file.
    pub key: Option<String>,
    /// The version the store gave.
    #[serde(default)]
    pub tag: String,
    pub name: String,
    pub version: String,
    /// The folder the engine loads it from.
    pub dir: PathBuf,
    pub on: bool,
    #[serde(default)]
    pub popup: Option<String>,
    #[serde(default)]
    pub options: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

impl Record {
    /// An address of one of its pages.
    pub fn url(&self, page: &str) -> String {
        format!("chrome-extension://{}/{page}", self.id)
    }

    pub fn icon_png(&self) -> Option<Vec<u8>> {
        std::fs::read(safe_file(&self.dir, self.icon.as_deref()?)?).ok()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub items: Vec<Record>,
}

impl List {
    pub fn get(&self, id: &str) -> Option<&Record> {
        self.items.iter().find(|r| r.id == id)
    }

    /// Adds it, or takes the place of the one with the same id.
    pub fn put(&mut self, r: Record) {
        match self.items.iter_mut().find(|x| x.id == r.id) {
            Some(x) => *x = r,
            None => self.items.push(r),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|r| r.id != id);
    }

    pub fn on(&self) -> impl Iterator<Item = &Record> {
        self.items.iter().filter(|r| r.on)
    }

    /// After the data folder moved (the rename to Lutra): points records whose folder is
    /// gone at the same place under `root` (the new `extensions` folder). Returns the ids
    /// that moved; the engine must load those again from the new folder.
    pub fn relocate(&mut self, root: &Path) -> Vec<String> {
        let mut moved = vec![];
        for r in &mut self.items {
            if r.dir.is_dir() {
                continue;
            }
            let parts: Vec<_> = r.dir.components().collect();
            let Some(i) = parts.iter().rposition(|c| c.as_os_str() == crate::store::files::EXTENSION_DIR) else { continue };
            let new = parts[i + 1..].iter().fold(root.to_path_buf(), |p, c| p.join(c));
            if new.is_dir() {
                r.dir = new;
                moved.push(r.id.clone());
            }
        }
        moved
    }
}

/// Deletes unpacked folders in `root` no installed extension uses (old versions, given up ones).
pub fn sweep(root: &Path, list: &List) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let p = e.path();
        if !list.items.iter().any(|r| r.dir.starts_with(&p)) {
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
}
