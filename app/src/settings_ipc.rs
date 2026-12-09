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
        // first-run page finished or skipped: remember it; opened at start, it gives way to a new tab
        Some("welcome_done") => {
            if !b.settings.welcome_done {
                let mut s = b.settings.clone();
                s.welcome_done = true;
                b.apply_settings(s);
            }
            if msg.get("close").and_then(Value::as_bool).unwrap_or(false) {
                b.blank_tab();
                b.close_tab(from);
            }
        }
        Some("clear_data") => {
            let on = |k: &str| msg.get(k).and_then(Value::as_bool).unwrap_or(false);
            b.clear_browsing(on("history"), on("cookies"), on("cache"), on("downloads"), move |ok| {
                // back through the queue: the page is answered from the event loop
                crate::events::push(crate::events::Ev::Page(from, crate::events::PageEv::Ipc(format!("{{\"cmd\":\"cleared\",\"ok\":{ok}}}"))));
            });
        }
        Some("cleared") => {
            let ok = msg.get("ok").and_then(Value::as_bool).unwrap_or(false);
            if let Some(p) = b.page(from) {
                p.eval(&format!("window.axnoxCleared && window.axnoxCleared({ok})"));
            }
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
        Some("default_browser") => {
            // register first so Windows lists this app, then let the user pick it there
            match crate::default_browser::register() {
                Ok(()) => crate::default_browser::open_settings(),
                Err(e) => crate::log::line(&e),
            }
            reply(b, from);
        }
        Some("open_download_dir") => crate::platform::open_folder(b.download_dir().map(std::path::PathBuf::from)),
        _ => {}
    }
}

/// Search engine icons from the favicon cache (sites visited before), as data URLs.
/// Engines without a cached icon are left out; the page shows a letter for them.
fn engine_icons(b: &Browser) -> serde_json::Value {
    let dir = b.data.join("favicons");
    let mut out = serde_json::Map::new();
    for (name, hosts) in [
        ("Google", &["google.com"][..]),
        ("Naver", &["search.naver.com", "naver.com"][..]),
        ("DuckDuckGo", &["duckduckgo.com"][..]),
        ("Bing", &["bing.com"][..]),
        ("custom", &[][..]),
    ] {
        let mut hosts: Vec<String> = hosts.iter().map(|h| h.to_string()).collect();
        if name == "custom" {
            hosts.push(crate::chrome::icon_key(&b.settings.search.template.replace("{q}", "")));
        }
        let png = hosts
            .iter()
            .filter(|h| crate::chrome::icon_file_ok(h))
            .find_map(|h| std::fs::read(dir.join(format!("{h}.png"))).ok());
        if let Some(png) = png {
            out.insert(name.into(), format!("data:image/png;base64,{}", base64(&png)).into());
        }
    }
    out.into()
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn reply(b: &Browser, to: TabId) {
    let data = json!({
        "settings": b.settings,
        "packDir": axnox_browser::pack::pack_dir().map(|p| p.display().to_string()),
        "packWarnings": crate::PACK_WARNINGS.with(|w| w.borrow().clone()),
        "downloadDir": b.download_dir(),
        "engineIcons": engine_icons(b),
        "isDefault": crate::default_browser::is_default(),
    });
    if let Some(p) = b.page(to) {
        p.eval(&format!("window.axnoxSettings && window.axnoxSettings({data})"));
    }
}
