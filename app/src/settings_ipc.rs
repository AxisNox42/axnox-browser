//! Messages from the internal settings page (`axnox://settings`). Only pages served from
//! the internal origin can reach this (checked in the IPC handler).
use crate::browser::Browser;
use lepton::store::Settings;
use lepton::tabs::TabId;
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
        Some("open_packs") => crate::platform::open_folder(lepton::pack::pack_dir()),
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
        Some(cmd) if cmd.starts_with("ext_") => b.ext_ipc(cmd, &msg),
        // the engine card's buttons
        Some("engine") => {
            use crate::browser::engine::EngineCmd;
            let cmd = match msg.get("do").and_then(Value::as_str) {
                Some("retry") => EngineCmd::Retry,
                Some("restart") => EngineCmd::Restart,
                Some("folder") => EngineCmd::OpenFolder,
                _ => return,
            };
            crate::events::push(crate::events::Ev::EngineCmd(cmd));
        }
        Some("open_download_dir") => crate::platform::open_folder(b.download_dir().map(std::path::PathBuf::from)),
        Some("history_list") => {
            let q = msg.get("q").and_then(Value::as_str).unwrap_or("");
            reply_history(b, from, q);
        }
        Some("history_delete") => {
            if let Some(url) = msg.get("url").and_then(Value::as_str) {
                b.delete_history(url);
            }
            let q = msg.get("q").and_then(Value::as_str).unwrap_or("");
            reply_history(b, from, q);
        }
        Some("history_clear") => {
            b.clear_history();
            reply_history(b, from, "");
        }
        Some("history_open") => {
            if let Some(url) = msg.get("url").and_then(Value::as_str) {
                b.open_tab(url, true, true);
            }
        }
        _ => {}
    }
}

/// Search engine icons from the favicon cache (sites visited before), as data URLs.
/// Engines without a cached icon are left out; the page shows a letter for them.
fn engine_icons(b: &Browser) -> serde_json::Value {
    let dir = b.data.join(lepton::store::files::FAVICONS);
    let mut out = serde_json::Map::new();
    let built_in = lepton::omnibox::ENGINES.iter().map(|e| (e.name, e.icon_hosts.iter().map(|h| h.to_string()).collect::<Vec<_>>()));
    let custom = ("custom", vec![crate::chrome::icon_key(&b.settings.search.template.replace("{q}", ""))]);
    for (name, hosts) in built_in.chain([custom]) {
        let png = hosts
            .iter()
            .filter(|h| crate::chrome::icon_file_ok(h))
            .find_map(|h| std::fs::read(dir.join(format!("{h}.png"))).ok());
        if let Some(png) = png {
            out.insert(name.into(), format!("data:image/png;base64,{}", lepton::extensions::base64(&png)).into());
        }
    }
    out.into()
}

/// Mouse gestures for the settings page: the shapes (with what they usually do) and what can be
/// chosen. Null where there are none (they need the engine's own windows).
fn gestures() -> Value {
    use lepton::gesture::{arrows, id, ACTIONS, SHAPES};
    if !cfg!(all(windows, feature = "cef")) {
        return Value::Null;
    }
    json!({
        "shapes": SHAPES.iter().map(|(n, d, a)| json!({ "id": n, "arrows": arrows(d), "usual": id(*a) })).collect::<Vec<_>>(),
        "actions": ACTIONS.iter().map(|(id, _, l)| json!({ "id": id, "name": l })).collect::<Vec<_>>(),
    })
}

fn reply(b: &Browser, to: TabId) {
    let data = json!({
        "settings": b.settings,
        "packDir": lepton::pack::pack_dir().map(|p| p.display().to_string()),
        "packWarnings": crate::PACK_WARNINGS.with(|w| w.borrow().clone()),
        "downloadDir": b.download_dir(),
        "engineIcons": engine_icons(b),
        "isDefault": crate::default_browser::is_default(),
        "appIcons": crate::app_icon::data_urls(),
        "engine": b.engine_json(),
        "gestures": gestures(),
    });
    if let Some(p) = b.page(to) {
        p.eval(&format!("window.axnoxSettings && window.axnoxSettings({data})"));
    }
}

fn reply_history(b: &Browser, to: TabId, query: &str) {
    let items = b.recent_history(query, 200);
    let data = json!({ "items": items, "private": b.private });
    if let Some(p) = b.page(to) {
        p.eval(&format!("window.axnoxHistory && window.axnoxHistory({data})"));
    }
}
