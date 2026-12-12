//! One web page per tab, behind the same `Page` surface on every engine:
//! - Windows, default: WebView2 (the system's Edge engine)
//! - Windows, `--features cef`: CEF shipped with the app (every process is `lepton.exe`)
//! - macOS: WKWebView
#[cfg(windows)]
pub mod dialogs;
#[cfg(all(windows, not(feature = "cef")))]
pub mod downloads;
#[cfg(all(windows, not(feature = "cef")))]
pub mod profile;
#[cfg(all(windows, not(feature = "cef")))]
mod windows;
#[cfg(all(windows, not(feature = "cef")))]
pub use windows::*;
#[cfg(all(windows, feature = "cef"))]
#[path = "cef/downloads.rs"]
pub mod downloads;
#[cfg(all(windows, feature = "cef"))]
#[path = "cef/profile.rs"]
pub mod profile;
#[cfg(all(windows, feature = "cef"))]
mod cef;
#[cfg(all(windows, feature = "cef"))]
pub use self::cef::*;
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
