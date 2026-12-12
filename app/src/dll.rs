//! Lepton as a DLL for CEF's bootstrap.exe (shipped renamed as `lepton.exe`, with Lepton's icons
//! and version info): bootstrap starts the engine sandbox, then calls `RunWinMain` here. Every
//! engine process (renderer, GPU, …) is that same exe, so Task Manager still shows only Lepton.
//! Without the CEF engine there is nothing to build here.
#![cfg_attr(not(feature = "cef"), allow(unused))]
#[cfg(all(windows, feature = "cef"))]
include!("app_main.rs");

/// Called by bootstrap.exe once the sandbox is set up.
#[cfg(all(windows, feature = "cef"))]
#[no_mangle]
pub extern "system" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _cmd_line: *const u16,
    _show: i32,
    sandbox_info: *mut std::ffi::c_void,
    _version_info: *mut std::ffi::c_void,
) -> i32 {
    webview::set_sandbox(sandbox_info);
    match main() {
        Ok(()) => 0,
        Err(_) => 1,
    }
}
