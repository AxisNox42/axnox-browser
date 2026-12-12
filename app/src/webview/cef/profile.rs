//! Profile-wide settings with CEF: page color scheme, third-party cookies, clearing data.
use cef::*;

/// `"dark"`, `"light"` or `"system"`: what pages see as `prefers-color-scheme`.
pub fn set_color_scheme(_any: &Browser, scheme: &str) {
    let mode = match scheme {
        "light" => ColorVariant::LIGHT,
        "system" => ColorVariant::SYSTEM,
        _ => ColorVariant::DARK,
    };
    if let Some(ctx) = request_context_get_global_context() {
        ctx.set_chrome_color_scheme(mode, 0);
    }
}

/// Nothing to do while running: `"strict"` (third-party cookies blocked) is a start-up switch,
/// see `app::preload_tracking`.
pub fn set_tracking(_any: &Browser, _level: &str) {}

/// Clears what the engine keeps: cookies and site storage, and/or the cache.
pub fn clear_data(any: &Browser, cookies: bool, cache: bool, done: impl FnOnce(bool) + 'static) {
    if cookies {
        crate::webview::devtools_call(any, "Network.clearBrowserCookies", serde_json::json!({}));
        crate::webview::devtools_call(any, "Storage.clearDataForOrigin", serde_json::json!({ "origin": "*", "storageTypes": "all" }));
    }
    if cache {
        crate::webview::devtools_call(any, "Network.clearBrowserCache", serde_json::json!({}));
    }
    done(true);
}
