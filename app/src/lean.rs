//! Keeping hidden tabs cheap. Windows: WebView2 memory target + suspend, EcoQoS on
//! renderer processes of tabs that are not on screen.
use crate::webview::Page;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::TrySuspendCompletedHandler;
use windows::core::Interface;
use wry::{MemoryUsageLevel, WebViewExtWindows};

/// Suspends a hidden page: timers and scripts stop, memory is trimmed.
pub fn freeze(p: &Page) {
    let _ = p.view.set_memory_usage_level(MemoryUsageLevel::Low);
    if let Ok(wv3) = p.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = wv3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
        }
    }
}

pub fn thaw(p: &Page) {
    if let Ok(wv3) = p.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = wv3.Resume();
        }
    }
    let _ = p.view.set_memory_usage_level(MemoryUsageLevel::Normal);
}

/// Runs a page's renderer in efficiency mode while it is not on screen.
pub fn background(p: &Page, on: bool) {
    crate::eco::set_page_eco(p, on);
}
