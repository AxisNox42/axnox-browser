//! Extensions with CEF: Chromium loads unpacked extensions only when it starts (`--load-extension`),
//! so adding, turning on or off and removing take effect at the next start. The list on the
//! extensions page is ours (`extensions.json`); the engine is asked nothing at run time.
use crate::events::{push, Ev, ExtEv};
use std::path::Path;

pub const SUPPORTED: bool = true;

/// "Adds" the unpacked extension in `dir`: its id comes from the manifest key (the store's or
/// the one we pinned); it runs from the next start.
pub fn add(_any: &cef::Browser, dir: &Path) {
    let r = lepton::extensions::manifest_id(dir).ok_or_else(|| "manifest.json에 key가 없어 id를 알 수 없습니다".to_string());
    push(Ev::Ext(ExtEv::Added(r)));
}

/// What the engine runs now: the ones loaded at start, all on.
pub fn list(_any: &cef::Browser) {
    let have = crate::webview::loaded_extensions().into_iter().map(|id| (id, true)).collect();
    push(Ev::Ext(ExtEv::Listed(have)));
}

/// From the next start.
pub fn set_enabled(_any: &cef::Browser, _id: &str, _on: bool) {}

/// From the next start.
pub fn remove(_any: &cef::Browser, _id: &str) {
    push(Ev::Ext(ExtEv::Removed));
}
