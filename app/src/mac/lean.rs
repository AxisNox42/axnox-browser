//! Keeping hidden tabs cheap. macOS: WebKit already suspends timers and painting of views
//! that are not on screen, and gives no memory-target or suspend call; nothing extra here.
use crate::webview::Page;

pub fn freeze(_p: &Page) {}
pub fn trim(_p: &Page) {}
pub fn untrim(_p: &Page) {}
pub fn thaw(_p: &Page) {}
