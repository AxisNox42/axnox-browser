//! The engine's GPU process keeps the memory that videos and closed pages took, until it ends. When no page draws a
//! video or a canvas any more it is ended here, and Chromium starts a fresh one at once
//! (rules: [`lepton::memory::GpuWatch`]). It must end with exit code 0: any other code counts as
//! a crash, and after three of those Chromium turns WebGL and hardware drawing off.
use super::client;
use cef::*;
use lepton::memory::{Drawn, GpuWatch};
use lepton::tuning;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};

const ASK_JS: &str = include_str!("../../inject/drawn.js");

/// A question to every frame of every page: what do you draw?
struct Look {
    pid: u32,
    now: u64,
    /// Frames that have not answered: (page, frame, main frame).
    waiting: HashSet<(i32, String, bool)>,
    found: Drawn,
}

thread_local! {
    static WATCH: RefCell<GpuWatch> = RefCell::default();
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(h: *mut c_void, class: i32, buf: *mut c_void, len: u32, out: *mut u32) -> i32;
}

/// The command line of one of our processes.
fn command_line(pid: u32) -> Option<String> {
    const COMMAND_LINE: i32 = 60;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        // a UNICODE_STRING (length in bytes, then a pointer) followed by the text; u64s keep it aligned
        let mut buf = vec![0u64; 8192];
        let r = NtQueryInformationProcess(h.0, COMMAND_LINE, buf.as_mut_ptr() as *mut _, (buf.len() * 8) as u32, std::ptr::null_mut());
        let _ = CloseHandle(h);
        if r < 0 {
            return None;
        }
        let len = (buf[0] & 0xFFFF) as usize / 2;
        let text = buf[1] as *const u16;
        if text.is_null() {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(text, len)))
    }
}

/// A tab was discarded for the memory limit: what it drew may still be there.
pub fn discarded() {
    WATCH.with(|w| w.borrow_mut().discarded());
}

/// Called now and then with the engine's processes: asks the pages if the GPU process is big.
pub fn check(children: &[u32], now: u64) {
    let Some(pid) = children.iter().copied().find(|&p| command_line(p).is_some_and(|c| c.contains("--type=gpu-process"))) else { return };
    let mb = crate::mem::of(pid).map_or(0, |(_, commit)| commit as u64 >> 20);
    if !GpuWatch::big(mb) {
        return;
    }
    let js = CefString::from(ASK_JS);
    let mut waiting = HashSet::new();
    let pages = client::open_pages();
    for b in &pages {
        let mut ids = CefStringList::new();
        b.frame_identifiers(Some(&mut ids));
        for id in ids {
            if let Some(f) = b.frame_by_identifier(Some(&CefString::from(id.as_str()))) {
                waiting.insert((b.identifier(), id, f.is_main() == 1));
            }
        }
    }
    let ask: Vec<_> = waiting.iter().cloned().collect();
    LOOK.with(|l| *l.borrow_mut() = Some(Look { pid, now, waiting, found: Drawn::Nothing }));
    for (page, id, _) in ask {
        if let Some(f) = pages.iter().find(|b| b.identifier() == page).and_then(|b| b.frame_by_identifier(Some(&CefString::from(id.as_str())))) {
            f.execute_java_script(Some(&js), None, 0);
        }
    }
    slint::Timer::single_shot(tuning::GPU_ASK, move || {
        if LOOK.with(|l| l.borrow().as_ref().is_some_and(|l| l.now == now)) {
            decide();
        }
    });
}

/// A frame's answer (`drawn:video`, `drawn:canvas`, `drawn:nothing`). Each speaks only for itself.
pub(super) fn answer(page: i32, frame: &str, what: &str) {
    let all = LOOK.with(|l| {
        let mut l = l.borrow_mut();
        let Some(l) = l.as_mut() else { return false };
        let n = l.waiting.len();
        l.waiting.retain(|(p, f, _)| *p != page || f != frame);
        if l.waiting.len() == n {
            return false;
        }
        match what {
            "video" => l.found = Drawn::Video,
            "canvas" if l.found == Drawn::Nothing => l.found = Drawn::Canvas,
            _ => {}
        }
        l.waiting.is_empty()
    });
    if all {
        decide();
    }
}

fn decide() {
    let Some(l) = LOOK.with(|l| l.borrow_mut().take()) else { return };
    // frames that run no scripts at all (a sandboxed ad) never answer; a page's main frame must
    let silent = l.waiting.iter().any(|(.., main)| *main);
    let drawn = if silent && l.found == Drawn::Nothing { Drawn::Unknown } else { l.found };
    let restart = WATCH.with(|w| w.borrow_mut().saw(l.now, drawn));
    crate::log::line(&format!("gpu {} big, pages draw {drawn:?}, restart: {restart}", l.pid));
    if restart {
        crate::events::push(crate::events::Ev::GpuRestart(l.pid));
    }
}

/// Ends it; Chromium starts the next one.
pub fn end(pid: u32) {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return };
        let r = TerminateProcess(h, 0);
        crate::log::line(&format!("gpu process ended: {}", r.is_ok()));
        let _ = CloseHandle(h);
    }
}
