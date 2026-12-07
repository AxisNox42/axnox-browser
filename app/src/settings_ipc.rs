//! Messages from the internal settings page (`axnox://settings`). Only pages served from
//! the internal origin can reach this (checked in the IPC handler).
use crate::browser::Browser;
use axnox_browser::store::Settings;
use axnox_browser::tabs::TabId;
use serde_json::{json, Value};

pub fn handle(b: &mut Browser, from: TabId, body: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(body) else { return };
    match msg.get("cmd").and_then(Value::as_str) {
        Some("settings_get") => reply(b, from),
        Some("settings_set") => {
            if let Some(Ok(s)) = msg.get("value").map(|v| serde_json::from_value::<Settings>(v.clone())) {
                b.apply_settings(s);
            }
            reply(b, from);
        }
        Some("open_packs") => crate::platform::open_folder(axnox_browser::pack::pack_dir()),
        Some("pick_download_dir") => {
            let start = b.download_dir();
            if let Some(dir) = crate::webview::downloads::pick_folder(b.owner(), start.as_deref()) {
                let mut s = b.settings.clone();
                s.download_dir = Some(dir);
                b.apply_settings(s);
            }
            reply(b, from);
        }
        Some("reset_download_dir") => {
            let mut s = b.settings.clone();
            s.download_dir = None;
            b.apply_settings(s);
            reply(b, from);
        }
        Some("open_download_dir") => crate::platform::open_folder(b.download_dir().map(std::path::PathBuf::from)),
        _ => {}
    }
}

fn reply(b: &Browser, to: TabId) {
    let data = json!({
        "settings": b.settings,
        "packDir": axnox_browser::pack::pack_dir().map(|p| p.display().to_string()),
        "packWarnings": crate::PACK_WARNINGS.with(|w| w.borrow().clone()),
        "downloadDir": b.download_dir(),
    });
    if let Some(p) = b.page(to) {
        p.eval(&format!("window.axnoxSettings && window.axnoxSettings({data})"));
    }
}
