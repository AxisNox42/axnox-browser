//! Memory use: which processes are Lutra's, and when the engine's GPU process starts over.
//! The app measures; what to do about it is decided here (and in [`crate::tabs::Tabs::discard_idle`]).
use crate::tuning::{GPU_BIG_MB, GPU_QUIET_S};

/// One running process.
#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
}

/// `root` and every engine process below it. Other programs it started (an opened download) are
/// not ours: only children with one of the `ours` names count.
pub fn family(procs: &[Proc], root: u32, ours: &[&str]) -> Vec<u32> {
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        let parent = out[i];
        for p in procs {
            if p.parent == parent && !out.contains(&p.pid) && ours.iter().any(|o| p.exe.eq_ignore_ascii_case(o)) {
                out.push(p.pid);
            }
        }
        i += 1;
    }
    out
}

/// What the open pages hold that the GPU process draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    /// A video that plays, or that is paused with a picture.
    Video,
    /// A canvas: its picture would be lost.
    Canvas,
    Nothing,
    /// A page did not answer.
    Unknown,
}

/// The GPU process keeps the memory that videos and closed pages took. It starts over once no
/// page needs it: there was a video or a tab was discarded, nothing drawn for a while, and still
/// big. One restart for each, so a process that is big for another reason is not restarted again
/// and again.
#[derive(Debug, Default)]
pub struct GpuWatch {
    /// Something was there that may have left memory behind.
    left: bool,
    quiet_since: Option<u64>,
}

impl GpuWatch {
    /// Whether the pages need asking at all.
    pub fn big(commit_mb: u64) -> bool {
        commit_mb >= GPU_BIG_MB
    }

    /// A tab was discarded for the memory limit.
    pub fn discarded(&mut self) {
        self.left = true;
    }

    /// The pages answered at `now` (seconds). True: restart the GPU process now.
    pub fn saw(&mut self, now: u64, d: Drawn) -> bool {
        if d == Drawn::Video {
            self.left = true;
        }
        if d != Drawn::Nothing || !self.left {
            self.quiet_since = None;
            return false;
        }
        if now.saturating_sub(*self.quiet_since.get_or_insert(now)) < GPU_QUIET_S {
            return false;
        }
        *self = GpuWatch::default();
        true
    }
}
