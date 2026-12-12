//! EcoQoS for renderer processes that draw nothing on screen (CEF): each page's renderer says
//! which process it is; the renderers of the pages on screen run normally, the rest in
//! efficiency mode. Tabs of the same site share a renderer, so this is decided per process.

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
        let ok = SetProcessInformation(h, ProcessPowerThrottling, &state as *const _ as *const _, std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32).is_ok();
        let _ = CloseHandle(h);
        ok
    }
}

/// Re-decides every page renderer. `visible`: the pages on screen.
pub fn refresh(_env: &(), visible: &[cef::Browser]) {
    let keep: Vec<u32> = visible.iter().filter_map(crate::webview::renderer_pid_of).collect();
    let mut changed = vec![];
    for pid in crate::webview::renderer_pids() {
        let eco = !keep.contains(&pid);
        if set_eco(pid, eco) {
            changed.push((pid, eco));
        }
    }
    crate::log::line(&format!("eco {changed:?}"));
}
