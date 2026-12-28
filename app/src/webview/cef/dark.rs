//! "밝은 사이트도 어둡게": the engine's own dark mode for light pages, a preference of its profile
//! that open pages follow at once. (The DevTools override does the same, but a page that is being
//! left loses it a frame early and flashes white.) `inject/dark.js` keeps it off pages that are dark already and off the
//! websites the user picked.
use super::client;
use cef::*;
use lepton::gesture::{covering, site};
use std::cell::{Cell, RefCell};

const PREF: &str = "webkit.webprefs.force_dark_mode_enabled";
const DARK_JS: &str = include_str!("../../inject/dark.js");

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    /// Websites it is off on: from the settings, and from private windows (never written down).
    static OFF: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static OFF_PRIVATE: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}

pub fn on() -> bool {
    ON.with(Cell::get)
}

pub fn site_off(s: &str) -> bool {
    [&OFF, &OFF_PRIVATE].iter().any(|l| l.with(|l| covering(&l.borrow(), s).is_some()))
}

/// The settings took effect: every open page follows.
pub fn set(s: &lepton::store::Settings) {
    let on = s.page_theme == lepton::store::THEME_FORCE;
    let switched = ON.with(|o| o.replace(on)) != on;
    let listed = OFF.with(|o| std::mem::replace(&mut *o.borrow_mut(), s.dark_off_sites.clone())) != s.dark_off_sites;
    if switched {
        for b in &client::open_pages() {
            tell_engine(b);
        }
    }
    if switched || (listed && on) {
        mark_all();
    }
}

/// Turned off on `s` from a private window, or on again.
pub fn set_private_off(s: &str, off: bool) {
    OFF_PRIVATE.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|e| covering(std::slice::from_ref(e), s).is_none());
        if off {
            l.push(s.to_string());
        }
    });
    mark_all();
}

/// A tab got this page: its profile (a private window has its own) follows the setting.
pub(super) fn start(b: &Browser) {
    tell_engine(b);
}

/// A document was put in a frame (its scripts have not run yet).
pub(super) fn loaded(b: &Browser, f: &Frame) {
    if on() && is_page(b) {
        mark(b, f);
    }
}

fn tell_engine(b: &Browser) {
    let Some(ctx) = b.host().and_then(|h| h.request_context()) else { return };
    let key = CefString::from(PREF);
    let now = ctx.preference(Some(&key)).is_some_and(|v| v.bool() == 1);
    if now == on() {
        return;
    }
    let Some(mut v) = value_create() else { return };
    v.set_bool(on() as i32);
    // (not `default()`: without a string to write the reason in, the engine ignores the call)
    let mut why = CefString::from("no reason");
    if ctx.set_preference(Some(&key), Some(&mut v), Some(&mut why)) != 1 {
        crate::log::line(&format!("dark pages: the engine refused: {why}"));
    }
}

fn page_url(b: &Browser) -> String {
    b.main_frame().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default()
}

/// Not an extension's popup.
fn is_page(b: &Browser) -> bool {
    !page_url(b).starts_with("chrome-extension:")
}

/// A frame goes by the website of the page it is in.
fn mark(b: &Browser, f: &Frame) {
    let mode = match (on(), site(&page_url(b)).is_some_and(|s| site_off(&s))) {
        (false, _) => "none",
        (_, true) => "off",
        _ => "auto",
    };
    f.execute_java_script(Some(&CefString::from(DARK_JS.replace("__MODE__", mode).as_str())), None, 0);
}

fn mark_all() {
    for b in client::open_pages().iter().filter(|b| is_page(b)) {
        let mut ids = CefStringList::new();
        b.frame_identifiers(Some(&mut ids));
        for id in ids {
            if let Some(f) = b.frame_by_identifier(Some(&CefString::from(id.as_str()))) {
                mark(b, &f);
            }
        }
    }
}
