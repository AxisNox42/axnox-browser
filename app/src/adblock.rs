//! Ad and tracker blocking with the bundled uBlock Origin Lite (MV3: blocking runs inside the
//! engine, no round trip to the app per request). Installed once into the WebView2 profile;
//! the setting only enables or disables it.
use std::path::{Path, PathBuf};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, CoTaskMemPWSTR, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler,
};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};

/// `<exe folder>\extensions\ubol` — shipped next to the app by the installer.
pub fn bundled_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("extensions").join("ubol");
    dir.join("manifest.json").is_file().then_some(dir)
}

fn is_ubol(name: &str) -> bool {
    name.contains("uBlock")
}

/// Makes the profile match the setting: install if missing (and wanted), then enable/disable.
pub fn sync(wv: &ICoreWebView2, dir: Option<&Path>, on: bool) {
    let Ok(profile) = unsafe { wv.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) }.and_then(|p| p.cast::<ICoreWebView2Profile7>())
    else {
        crate::log::line("adblock: extensions not supported by this WebView2");
        return;
    };
    let dir = dir.map(Path::to_path_buf);
    let p2 = profile.clone();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
        hr?;
        let mut found = false;
        if let Some(list) = list {
            let mut n = 0u32;
            unsafe { list.Count(&mut n)? };
            for i in 0..n {
                let ext = unsafe { list.GetValueAtIndex(i)? };
                let mut name = PWSTR::null();
                unsafe { ext.Name(&mut name)? };
                if !is_ubol(&CoTaskMemPWSTR::from(name).to_string()) {
                    continue;
                }
                found = true;
                let mut enabled = BOOL(0);
                unsafe { ext.IsEnabled(&mut enabled)? };
                if enabled.as_bool() != on {
                    unsafe { ext.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(()))))? };
                }
                crate::log::line(&format!("adblock: present, enabled {on}"));
            }
        }
        if !found && on {
            match &dir {
                Some(d) => unsafe {
                    p2.AddBrowserExtension(
                        &HSTRING::from(d.as_path()),
                        &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(|hr, _| {
                            crate::log::line(&format!("adblock: installed {hr:?}"));
                            Ok(())
                        })),
                    )?;
                },
                None => crate::log::line("adblock: bundled extension missing"),
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile.GetBrowserExtensions(&handler);
    }
}
