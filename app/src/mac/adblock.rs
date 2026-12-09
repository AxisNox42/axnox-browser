//! Ad blocking: WebView2 runs the bundled uBlock Origin Lite extension. WKWebView has no
//! extensions; content-blocking rules come in a later version.
use std::path::{Path, PathBuf};

pub fn bundled_dir() -> Option<PathBuf> {
    None
}

pub fn sync(_wv: &wry::WebView, _dir: Option<&Path>, _on: bool) {}
