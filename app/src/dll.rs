//! Lutra as a DLL for CEF's bootstrap.exe (shipped renamed as `lutra.exe`, with Lutra's icons
//! and version info): bootstrap starts the engine sandbox, then calls `RunWinMain` here. Every
//! engine process (renderer, GPU, …) is that same exe, so Task Manager still shows only Lutra.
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
    // the engine is downloaded later (libcef.dll is delay-loaded): until it's there, Lutra runs
    // on WebView2 (`lutra-webview.exe`, the other build in the install folder) instead
    match engine_dir() {
        Some(Some(dir)) => {
            set_dll_dir(&dir);
            webview::set_engine_dir(dir);
        }
        Some(None) => {} // a development bundle: the engine is next to the exe
        None => return run_fallback(),
    }
    webview::set_sandbox(sandbox_info);
    let r = main();
    log::line("main returned");
    match r {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Where the engine is: `Some(Some(dir))` the downloaded one, `Some(None)` next to the exe,
/// `None` not there yet.
#[cfg(all(windows, feature = "cef"))]
fn engine_dir() -> Option<Option<std::path::PathBuf>> {
    // an engine process (renderer, GPU, …): the browser process passed the folder on (the
    // sandbox leaves it no environment to find it by)
    let switch = format!("--{}=", webview::ENGINE_DIR_SWITCH);
    if let Some(dir) = std::env::args().find_map(|a| a.strip_prefix(&switch).map(std::path::PathBuf::from)) {
        return Some(Some(dir));
    }
    let exe = std::env::current_exe().ok()?;
    if exe.parent().is_some_and(|d| d.join("libcef.dll").is_file()) {
        return Some(None);
    }
    let m = lepton::engine_pkg::builtin();
    // the first start after a rename: the engine moves with the folder it is in. Before it is
    // loaded, a loaded libcef.dll would keep the folder from ever moving.
    let test = std::env::var_os(lepton::engine_pkg::ROOT_ENV).is_some() || std::env::args().any(|a| a == "--data-dir");
    if let (false, Some(local)) = (test, std::env::var_os("LOCALAPPDATA")) {
        lepton::store::move_old_dir(std::path::Path::new(&local));
    }
    let root = lepton::engine_pkg::root();
    // the built-in engine, or until it is downloaded the previous build of the same CEF release
    let v = lepton::engine_pkg::usable(&root, &m.version)?;
    // this process only, read by engine_fetch::wanted (set before any other thread starts)
    std::env::set_var(crate::engine_fetch::RUNNING_ENV, &v);
    Some(Some(lepton::engine_pkg::dir(&root, &v)))
}

#[cfg(all(windows, feature = "cef"))]
fn set_dll_dir(dir: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let _ = windows::Win32::System::LibraryLoader::SetDllDirectoryW(windows::core::PCWSTR(w.as_ptr()));
    }
}

/// Starts `lutra-webview.exe` with our arguments and ends (it fetches the engine meanwhile).
#[cfg(all(windows, feature = "cef"))]
fn run_fallback() -> i32 {
    let Some(alt) = std::env::current_exe().ok().map(|e| e.with_file_name("lutra-webview.exe")) else { return 1 };
    match std::process::Command::new(alt).args(std::env::args_os().skip(1)).spawn() {
        Ok(_) => 0,
        Err(_) => 1,
    }
}
