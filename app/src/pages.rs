//! Internal pages (`lutra://newtab`, `lutra://settings`). WebView2 can't load a custom scheme
//! directly, so wry serves them at `https://lutra.localhost/…`; the address bar shows `lutra://…`.
//! Addresses from before the renames (`lepton://…`, `axnox://…`: saved sessions, history) still open.
use std::borrow::Cow;
use http::{header::CONTENT_TYPE, Request, Response};

pub const SCHEME: &str = "lutra";
#[cfg(not(target_os = "macos"))]
pub const ORIGIN: &str = "https://lutra.localhost/";
/// WebKit loads the custom scheme itself.
#[cfg(target_os = "macos")]
pub const ORIGIN: &str = "lutra://localhost/";
/// How the browser's own pages start in the address bar.
pub const PREFIX: &str = "lutra://";
/// The same before the renames.
const OLD_PREFIXES: [&str; 2] = ["lepton://", "axnox://"];
#[cfg(not(target_os = "macos"))]
const OLD_ORIGINS: [&str; 2] = ["https://lepton.localhost/", "https://axnox.localhost/"];
#[cfg(target_os = "macos")]
const OLD_ORIGINS: [&str; 2] = ["lepton://localhost/", "axnox://localhost/"];

/// `url` after whichever of `prefixes` it starts with.
fn after<'a>(url: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| url.strip_prefix(p))
}
pub const NEWTAB: &str = "lutra://newtab";
pub const SETTINGS: &str = "lutra://settings";
/// First-run setup, opened once after install (and from Settings > 시작).
pub const WELCOME: &str = "lutra://welcome";
/// How-to pages with pictures (menu › 사용 방법, F1).
pub const HELP: &str = "lutra://help";
/// The empty second pane of a dual tab, until a link is clicked.
pub const DUAL: &str = "lutra://dual";

pub const EXTENSIONS: &str = "lutra://extensions";
pub const HISTORY: &str = "lutra://history";
/// What changed in each version, with pictures (opened once after an update).
pub const NEWS: &str = "lutra://news";

/// The update news (`pages/news.json`): `[{ "version": "1.1.0", ... }]`.
const NEWS_JSON: &str = include_str!("../pages/news.json");

/// Whether `version` has update news.
pub fn has_news(version: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(NEWS_JSON)
        .ok()
        .and_then(|v| v.as_array().map(|a| a.iter().any(|e| e["version"] == version)))
        .unwrap_or(false)
}

/// What to give the web view for a URL the user (or the app) wants to open.
pub fn to_load(url: &str) -> String {
    match url.strip_prefix(PREFIX).or_else(|| after(url, &OLD_PREFIXES)) {
        Some(rest) => format!("{ORIGIN}{rest}"),
        None => url.to_string(),
    }
}

/// What to show in the address bar and store for a URL the web view reports.
pub fn to_display(url: &str) -> String {
    match url.strip_prefix(ORIGIN).or_else(|| after(url, &OLD_ORIGINS)).or_else(|| after(url, &OLD_PREFIXES)) {
        Some(rest) => format!("{PREFIX}{}", rest.trim_end_matches('/')),
        None => url.to_string(),
    }
}

pub fn is_internal(url: &str) -> bool {
    url.starts_with(PREFIX) || after(url, &OLD_PREFIXES).is_some()
}

pub fn is_newtab(url: &str) -> bool {
    to_display(url) == NEWTAB
}

pub fn serve(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().trim_start_matches('/');
    if path == "app.js" {
        let js = app_js().into_bytes();
        return Response::builder().header(CONTENT_TYPE, "text/javascript; charset=utf-8").body(Cow::Owned(js)).unwrap_or_default();
    }
    let Some((name, body)) = FILES.iter().find(|(name, _)| *name == path || (name.strip_suffix(".html") == Some(path))) else {
        return Response::builder()
            .status(404)
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Cow::Borrowed("없는 페이지".as_bytes()))
            .unwrap_or_default();
    };
    let mime = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        _ => "image/webp",
    };
    Response::builder().header(CONTENT_TYPE, mime).body(Cow::Borrowed(*body)).unwrap_or_default()
}

macro_rules! files {
    ($($name:literal),* $(,)?) => { &[$(($name, include_bytes!(concat!("../pages/", $name)) as &[u8])),*] };
}

/// Everything the internal pages are made of (`x.html` is served as `x`).
const FILES: &[(&str, &[u8])] = files![
    "newtab.html",
    "dual.html",
    "settings.html",
    "settings.js",
    "welcome.html",
    "welcome.js",
    "help.html",
    "help.js",
    "extensions.html",
    "extensions.js",
    "history.html",
    "history.js",
    "news.html",
    "news.js",
    "news.json",
    "news/1.8.0-video.webp",
    "news/1.7.0-before.webp",
    "news/1.7.0-after.webp",
    "news/1.7.0-menu.webp",
    "news/1.6.0-memory-before.webp",
    "news/1.6.0-memory-after.webp",
    "news/1.6.0-limit.webp",
    "news/1.5.1-ctrl-before.webp",
    "news/1.5.1-ctrl-after.webp",
    "news/1.5.0-dual-link.webp",
    "news/1.5.0-dual-buttons.webp",
    "news/1.4.0-gesture-draw.webp",
    "news/1.4.0-gesture-choose.webp",
    "news/1.4.0-gesture-site.webp",
    "news/1.3.0-name-before.webp",
    "news/1.3.0-name-after.webp",
    "news/1.2.7-video-before.webp",
    "news/1.2.7-video-after.webp",
    "news/1.2.8-store-before.webp",
    "news/1.2.8-store-after.webp",
    "news/1.2.8-panel-before.webp",
    "news/1.2.8-panel-after.webp",
    "news/1.2.6-loading-before.webp",
    "news/1.2.6-loading-after.webp",
    "news/1.2.5-newtab-before.webp",
    "news/1.2.5-newtab-after.webp",
    "news/1.2.4-slide-before.webp",
    "news/1.2.4-slide-after.webp",
    "news/1.2.3-sidebar-before.webp",
    "news/1.2.3-sidebar-after.webp",
    "news/1.2.3-rightclick-after.webp",
    "news/1.2.2-space-x-before.webp",
    "news/1.2.2-space-x-after.webp",
    "news/1.2.2-switch-before.webp",
    "news/1.2.2-switch-after.webp",
    "news/1.2.1-codecs-before.webp",
    "news/1.2.1-codecs-after.webp",
    "news/1.2.0-engine-ready-after.webp",
    "news/1.2.0-engine-card-after.webp",
    "news/1.2.0-compact-banner-after.webp",
    "news/1.2.0-second-start-after.webp",
    "news/1.1.0-settings-after.webp",
    "news/1.1.0-videomenu-before.webp",
    "news/1.1.0-videomenu-after.webp",
    "base.css",
    "guide/tour-1.webp",
    "guide/tour-2.webp",
    "guide/tour-3.webp",
    "guide/tour-4.webp",
    "guide/tour-5.webp",
    "guide/help-tabmenu.webp",
    "guide/help-menu.webp",
    "guide/help-settings.webp",
];

/// `app.js`: what the pages need to know from the app — search engines, shortcuts, limits.
/// `pages/app.js` is a copy for looking at the pages in a plain browser (kept current by a test).
pub fn app_js() -> String {
    use lepton::{keys, layout, omnibox};
    let engines: Vec<_> = omnibox::ENGINES
        .iter()
        .map(|e| serde_json::json!({ "name": e.name, "template": e.template, "host": e.icon_hosts[0] }))
        .collect();
    let labels = |mac: bool| -> serde_json::Map<String, serde_json::Value> {
        keys::BINDINGS.iter().map(|b| (b.id.to_string(), b.label(mac).into())).collect()
    };
    let data = serde_json::json!({
        "engines": engines,
        "keys": labels(false),
        "keysMac": labels(true),
        "side": { "min": layout::SIDE_MIN, "max": layout::SIDE_MAX, "size": layout::SIDE_SIZE },
    });
    format!("{APP_JS_HEAD}const AXNOX = {};\n{APP_JS_TAIL}", serde_json::to_string_pretty(&data).unwrap_or_default())
}

const APP_JS_HEAD: &str = "// Made by the app (app/src/pages.rs): search engines, shortcuts and limits the pages share.\n";
const APP_JS_TAIL: &str = r#"AXNOX.key = (id) => (/Mac/.test(navigator.platform) ? AXNOX.keysMac : AXNOX.keys)[id] ?? id;
// <kbd data-key="new-tab"></kbd> shows that shortcut
document.addEventListener("DOMContentLoaded", () => {
  for (const el of document.querySelectorAll("[data-key]")) el.textContent = AXNOX.key(el.dataset.key);
});
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_pictures_are_in_the_app() {
        let news: serde_json::Value = serde_json::from_str(NEWS_JSON).expect("pages/news.json parses");
        for v in news.as_array().expect("a list of versions") {
            assert!(v["version"].is_string() && v["items"].is_array(), "{v}");
            for it in v["items"].as_array().unwrap() {
                for key in ["before", "after"] {
                    if let Some(p) = it[key].as_str() {
                        assert!(FILES.iter().any(|(n, _)| *n == p), "{p} is not in FILES");
                    }
                }
            }
        }
        assert!(has_news(env!("CARGO_PKG_VERSION")), "this version has no update news");
    }

    #[test]
    fn preview_copy_of_app_js_is_current() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("pages/app.js");
        let have = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
        if have != app_js() {
            std::fs::write(&file, app_js()).unwrap();
            panic!("pages/app.js was out of date: written again, run the test once more");
        }
    }
}
