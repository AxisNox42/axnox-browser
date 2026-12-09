//! Efficiency mode for hidden renderers: WebKit's web content processes are managed by the
//! system on macOS (App Nap), so there is nothing to set per process.
pub fn refresh(_env: &(), _visible: &[&wry::WebView]) {}
