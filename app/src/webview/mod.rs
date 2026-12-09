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
#[cfg(target_os = "macos")]
#[path = "../mac/downloads.rs"]
pub mod downloads;
#[cfg(target_os = "macos")]
#[path = "../mac/profile.rs"]
pub mod profile;
#[cfg(target_os = "macos")]
#[path = "../mac/webview.rs"]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
