//! EcoQoS for renderer processes that draw nothing on screen.
//!
//! WebView2 lists each renderer process with the frames it hosts. A renderer that hosts the
//! visible tab's main frame runs normally; every other renderer runs in efficiency mode.
//! Tabs of the same site can share a renderer, so this is decided per process, not per tab.
use webview2_com::GetProcessExtendedInfosCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION,
};

/// Turns EcoQoS on or off for one process.
pub fn set_eco(pid: u32, on: bool) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else { return false };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        };
        let ok = SetProcessInformation(
            h,
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

/// Re-decides every renderer. `visible` is the page on screen (if any).
pub fn refresh(env: &ICoreWebView2Environment, visible: Option<ICoreWebView2>) {
    let Ok(env13) = env.cast::<ICoreWebView2Environment13>() else { return };
    let visible_frame = visible.and_then(|wv| wv.cast::<ICoreWebView2_20>().ok()).and_then(|wv| {
        let mut id = 0u32;
        unsafe { wv.FrameId(&mut id) }.ok().map(|_| id)
    });
    let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |hr, list| {
        hr?;
        let Some(list) = list else { return Ok(()) };
        let mut n = 0u32;
        unsafe { list.Count(&mut n)? };
        let mut changed = Vec::new();
        for i in 0..n {
            let info = unsafe { list.GetValueAtIndex(i)? };
            let p = unsafe { info.ProcessInfo()? };
            let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
            let mut pid = 0i32;
            unsafe {
                p.Kind(&mut kind)?;
                p.ProcessId(&mut pid)?;
            }
            if kind != COREWEBVIEW2_PROCESS_KIND_RENDERER {
                continue;
            }
            let shows_visible = visible_frame.is_some_and(|vf| hosts_frame(&info, vf));
            if set_eco(pid as u32, !shows_visible) {
                changed.push((pid, !shows_visible));
            }
        }
        crate::log::line(&format!("eco {changed:?}"));
        Ok(())
    }));
    unsafe {
        let _ = env13.GetProcessExtendedInfos(&handler);
    }
}

fn hosts_frame(info: &ICoreWebView2ProcessExtendedInfo, frame: u32) -> bool {
    let Ok(frames) = (unsafe { info.AssociatedFrameInfos() }) else { return false };
    let Ok(it) = (unsafe { frames.GetIterator() }) else { return false };
    loop {
        let mut has = BOOL(0);
        if unsafe { it.HasCurrent(&mut has) }.is_err() || !has.as_bool() {
            return false;
        }
        if let Ok(f) = unsafe { it.GetCurrent() }.and_then(|f| f.cast::<ICoreWebView2FrameInfo2>()) {
            let mut id = 0u32;
            if unsafe { f.FrameId(&mut id) }.is_ok() && id == frame {
                return true;
            }
        }
        let mut next = BOOL(0);
        if unsafe { it.MoveNext(&mut next) }.is_err() || !next.as_bool() {
            return false;
        }
    }
}
