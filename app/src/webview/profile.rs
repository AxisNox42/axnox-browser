//! Profile-wide WebView2 settings from Settings: page color scheme, tracking prevention,
//! clearing browsing data. One profile serves every page, so setting it on any page is enough.
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::ClearBrowsingDataCompletedHandler;
use windows::core::Interface;

fn profile(wv: &ICoreWebView2) -> Option<ICoreWebView2Profile> {
    unsafe { wv.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).ok() }
}

/// `"dark"`, `"light"` or `"system"`: what pages see as `prefers-color-scheme`.
pub fn set_color_scheme(wv: &ICoreWebView2, scheme: &str) {
    let v = match scheme {
        "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        "system" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
    };
    if let Some(p) = profile(wv) {
        if let Err(e) = unsafe { p.SetPreferredColorScheme(v) } {
            crate::log::line(&format!("color scheme: {e}"));
        }
    }
}

/// `"none"`, `"basic"`, `"balanced"` (WebView2's default) or `"strict"`.
pub fn set_tracking(wv: &ICoreWebView2, level: &str) {
    let v = match level {
        "none" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
        "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
        _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
    };
    if let Some(p) = profile(wv).and_then(|p| p.cast::<ICoreWebView2Profile3>().ok()) {
        if let Err(e) = unsafe { p.SetPreferredTrackingPreventionLevel(v) } {
            crate::log::line(&format!("tracking prevention: {e}"));
        }
    }
}

/// Clears what the web engine keeps: cookies and site storage, and/or the cache.
/// `done` runs on the UI thread when the engine has finished.
pub fn clear_data(wv: &ICoreWebView2, cookies: bool, cache: bool, done: impl FnOnce(bool) + 'static) {
    let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
    if cookies {
        kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0;
    }
    if cache {
        kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE.0;
    }
    if kinds.0 == 0 {
        return done(true);
    }
    let Some(p) = profile(wv).and_then(|p| p.cast::<ICoreWebView2Profile2>().ok()) else { return done(false) };
    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |r| {
        done(r.is_ok());
        Ok(())
    }));
    if let Err(e) = unsafe { p.ClearBrowsingData(kinds, &handler) } {
        crate::log::line(&format!("clear browsing data: {e}"));
    }
}
