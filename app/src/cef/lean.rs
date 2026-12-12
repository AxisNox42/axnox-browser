//! Keeping hidden tabs cheap with CEF. A hidden page window already makes Chromium lower the
//! page's priority; freezing stops its timers and scripts (the Page Lifecycle "frozen" state),
//! and a memory-pressure signal makes it drop caches and decoded images.
use crate::webview::Page;
use serde_json::json;

/// Suspends a hidden page: timers and scripts stop, memory is trimmed.
pub fn freeze(p: &Page) {
    trim(p);
    p.devtools_call("Page.setWebLifecycleState", json!({ "state": "frozen" }));
}

/// A page just went out of sight: ask the engine to drop what it can right away.
pub fn trim(p: &Page) {
    p.devtools_call("Memory.simulatePressureNotification", json!({ "level": "moderate" }));
}

/// Back on screen: nothing to undo (pressure is a one-off signal).
pub fn untrim(_p: &Page) {}

pub fn thaw(p: &Page) {
    p.devtools_call("Page.setWebLifecycleState", json!({ "state": "active" }));
}
