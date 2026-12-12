//! Extensions on macOS: not offered yet (WebKit needs a different way, macOS 15.4 or later).
use std::path::Path;
use wry::WebView;

pub const SUPPORTED: bool = false;

pub fn add(_wv: &WebView, _dir: &Path) {}
pub fn list(_wv: &WebView) {}
pub fn set_enabled(_wv: &WebView, _id: &str, _on: bool) {}
pub fn remove(_wv: &WebView, _id: &str) {}
