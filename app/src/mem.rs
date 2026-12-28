//! How much memory Lutra and its engine use, as Task Manager counts it.
use lepton::memory::{family, Proc};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

pub struct Use {
    /// All processes (MB, the "Memory" column of Task Manager).
    pub total_mb: u64,
    /// The engine's processes (not this one).
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    pub children: Vec<u32>,
}

fn open(pid: u32) -> Option<HANDLE> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()
}

/// (private working set, allocated) in bytes. Older Windows 10 does not tell the first.
pub fn of(pid: u32) -> Option<(usize, usize)> {
    let h = open(pid)?;
    let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    let ok = unsafe { GetProcessMemoryInfo(h, &mut c as *mut _ as *mut _, c.cb) }.is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    ok.then_some((c.PrivateWorkingSetSize, c.PrivateUsage))
}

fn processes() -> Vec<Proc> {
    let mut out = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push(Proc { pid: e.th32ProcessID, parent: e.th32ParentProcessID, exe: String::from_utf16_lossy(&e.szExeFile[..n]) });
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn measure() -> Option<Use> {
    let me = std::process::id();
    let own = std::env::current_exe().ok()?.file_name()?.to_string_lossy().into_owned();
    let mut pids = family(&processes(), me, &[&own, "msedgewebview2.exe"]);
    let total: usize = pids.iter().filter_map(|&p| of(p)).map(|(ws, _)| ws).sum();
    pids.remove(0);
    Some(Use { total_mb: total as u64 >> 20, children: pids })
}
