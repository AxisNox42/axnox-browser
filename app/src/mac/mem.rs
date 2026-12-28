//! macOS: WebKit's processes belong to the system and it frees hidden pages itself, so the
//! memory limit does nothing here.
pub struct Use {
    pub total_mb: u64,
}

pub fn measure() -> Option<Use> {
    None
}
