//! Extensions in the WebView2 profile: add, enable, remove. Answers come later, as events.
use crate::events::{push, Ev, ExtEv};
use std::path::Path;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{Interface, BOOL, HSTRING, PWSTR};

pub const SUPPORTED: bool = true;

fn profile(wv: &ICoreWebView2) -> std::result::Result<ICoreWebView2Profile7, String> {
    unsafe { wv.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) }
        .and_then(|p| p.cast())
        .map_err(|_| "이 WebView2에서는 확장 프로그램을 쓸 수 없습니다".into())
}

fn id_of(e: &ICoreWebView2BrowserExtension) -> windows::core::Result<String> {
    let mut id = PWSTR::null();
    unsafe { e.Id(&mut id)? };
    Ok(CoTaskMemPWSTR::from(id).to_string())
}

/// Adds the unpacked extension in `dir` (or updates the one with the same id): `ExtEv::Added`.
pub fn add(wv: &ICoreWebView2, dir: &Path) {
    let fail = |e: String| push(Ev::Ext(ExtEv::Added(Err(e))));
    let p = match profile(wv) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(|hr, ext| {
        let r = match (hr, ext) {
            (Ok(()), Some(e)) => id_of(&e).map_err(|e| e.message()),
            (Err(e), _) => Err(format!("엔진이 확장 프로그램을 거절했습니다 ({})", e.message())),
            _ => Err("엔진이 확장 프로그램을 거절했습니다".into()),
        };
        push(Ev::Ext(ExtEv::Added(r)));
        Ok(())
    }));
    if let Err(e) = unsafe { p.AddBrowserExtension(&HSTRING::from(dir), &done) } {
        fail(e.message());
    }
}

/// Lists what the profile has: `ExtEv::Listed` with (id, enabled).
pub fn list(wv: &ICoreWebView2) {
    each(wv, |all| {
        let v = all
            .iter()
            .filter_map(|e| {
                let mut on = BOOL(0);
                unsafe { e.IsEnabled(&mut on).ok()? };
                Some((id_of(e).ok()?, on.as_bool()))
            })
            .collect();
        push(Ev::Ext(ExtEv::Listed(v)));
    });
}

pub fn set_enabled(wv: &ICoreWebView2, id: &str, on: bool) {
    find(wv, id, move |e| {
        let h = BrowserExtensionEnableCompletedHandler::create(Box::new(|hr| {
            if let Err(e) = hr {
                crate::log::line(&format!("extension enable: {e}"));
            }
            Ok(())
        }));
        let _ = unsafe { e.Enable(on, &h) };
    });
}

pub fn remove(wv: &ICoreWebView2, id: &str) {
    find(wv, id, |e| {
        let h = BrowserExtensionRemoveCompletedHandler::create(Box::new(|hr| {
            if let Err(e) = hr {
                crate::log::line(&format!("extension remove: {e}"));
            }
            push(Ev::Ext(ExtEv::Removed));
            Ok(())
        }));
        let _ = unsafe { e.Remove(&h) };
    });
}

fn find(wv: &ICoreWebView2, id: &str, f: impl FnOnce(&ICoreWebView2BrowserExtension) + 'static) {
    let id = id.to_string();
    each(wv, move |all| {
        if let Some(e) = all.iter().find(|e| id_of(e).is_ok_and(|x| x == id)) {
            f(e);
        }
    });
}

fn each(wv: &ICoreWebView2, f: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) + 'static) {
    let Ok(p) = profile(wv) else { return };
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
        hr?;
        let mut v = vec![];
        if let Some(l) = list {
            let mut n = 0u32;
            unsafe { l.Count(&mut n)? };
            for i in 0..n {
                v.push(unsafe { l.GetValueAtIndex(i)? });
            }
        }
        f(v);
        Ok(())
    }));
    let _ = unsafe { p.GetBrowserExtensions(&h) };
}
