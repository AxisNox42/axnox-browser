//! Profile settings on WebKit: page colour scheme, tracking prevention, clearing data.
use wry::WebView;

/// WebKit follows the app's appearance; a page-level override is not offered.
pub fn set_color_scheme(_wv: &WebView, _scheme: &str) {}

/// WebKit's Intelligent Tracking Prevention is always on.
pub fn set_tracking(_wv: &WebView, _level: &str) {}

/// WebKit clears cookies and cache together.
pub fn clear_data(wv: &WebView, cookies: bool, cache: bool, done: impl FnOnce(bool) + 'static) {
    let ok = if cookies || cache { wv.clear_all_browsing_data().is_ok() } else { true };
    done(ok);
}
