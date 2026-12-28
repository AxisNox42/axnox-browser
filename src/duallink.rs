//! Dual tab: which page changes of the first pane go to the second one instead. Most link clicks
//! are caught in the page (`app/src/inject/duallink.js`), which also works on sites that never
//! load a new page (YouTube). This is for the rest: links that a page's own script follows.

/// A page change the engine is about to make (Chromium's page transition numbers).
#[derive(Debug, Clone, Default)]
pub struct Nav<'a> {
    pub url: &'a str,
    pub method: &'a str,
    pub transition: i32,
    pub main_frame: bool,
    /// The user clicked or typed something just before.
    pub gesture: bool,
    pub redirect: bool,
}

const TYPE_MASK: i32 = 0xFF;
const LINK: i32 = 0;
const FORWARD_BACK: i32 = 0x0100_0000;

/// Is this a followed link? The address bar, back/forward, reload, forms and redirects are not.
pub fn follows_link(n: &Nav) -> bool {
    n.main_frame && n.gesture && !n.redirect && n.method.eq_ignore_ascii_case("GET") && n.transition & TYPE_MASK == LINK && n.transition & FORWARD_BACK == 0 && is_web(n.url)
}

/// Only web addresses open in the other pane (a page may ask for anything).
pub fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}
