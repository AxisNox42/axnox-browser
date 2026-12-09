//! One web page per tab. 0.1.0 only has the Windows (WebView2) implementation; macOS and
//! Linux get their own file here later with the same `Page` surface.
#[cfg(windows)]
pub mod downloads;
#[cfg(windows)]
pub mod profile;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
