//! Internal pages (`axnox://newtab`, `axnox://settings`). WebView2 can't load a custom scheme
//! directly, so wry serves them at `https://axnox.localhost/…`; the address bar shows `axnox://…`.
use std::borrow::Cow;
use wry::http::{header::CONTENT_TYPE, Request, Response};

pub const SCHEME: &str = "axnox";
#[cfg(not(target_os = "macos"))]
pub const ORIGIN: &str = "https://axnox.localhost/";
/// WebKit loads the custom scheme itself.
#[cfg(target_os = "macos")]
pub const ORIGIN: &str = "axnox://localhost/";
pub const NEWTAB: &str = "axnox://newtab";
/// First-run setup, opened once after install (and from Settings > 시작).
pub const WELCOME: &str = "axnox://welcome";

/// What to give the web view for a URL the user (or the app) wants to open.
pub fn to_load(url: &str) -> String {
    match url.strip_prefix("axnox://") {
        Some(rest) => format!("{ORIGIN}{rest}"),
        None => url.to_string(),
    }
}

/// What to show in the address bar and store for a URL the web view reports.
pub fn to_display(url: &str) -> String {
    match url.strip_prefix(ORIGIN) {
        Some(rest) => format!("axnox://{}", rest.trim_end_matches('/')),
        None => url.to_string(),
    }
}

pub fn is_newtab(url: &str) -> bool {
    to_display(url) == NEWTAB
}

pub fn serve(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path().trim_start_matches('/');
    let (body, mime): (&'static [u8], &str) = match path {
        "" | "newtab" => (include_bytes!("../pages/newtab.html"), "text/html; charset=utf-8"),
        "settings" => (include_bytes!("../pages/settings.html"), "text/html; charset=utf-8"),
        "welcome" => (include_bytes!("../pages/welcome.html"), "text/html; charset=utf-8"),
        "welcome.js" => (include_bytes!("../pages/welcome.js"), "text/javascript; charset=utf-8"),
        "settings.js" => (include_bytes!("../pages/settings.js"), "text/javascript; charset=utf-8"),
        "base.css" => (include_bytes!("../pages/base.css"), "text/css; charset=utf-8"),
        _ => {
            return Response::builder()
                .status(404)
                .header(CONTENT_TYPE, "text/plain; charset=utf-8")
                .body(Cow::Borrowed("없는 페이지".as_bytes()))
                .unwrap_or_default()
        }
    };
    Response::builder().header(CONTENT_TYPE, mime).body(Cow::Borrowed(body)).unwrap_or_default()
}
