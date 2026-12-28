//! Every built-in time, count and limit, in one place. Sizes the chrome draws with are in
//! `app/ui/theme.slint` (`Metrics`); the ones a UI pack may change are in [`crate::theme`].
use std::time::Duration;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

// ---- window ----
/// Smallest window (logical px; as `Metrics.window-min-*` in `theme.slint`).
pub const WINDOW_MIN: (f64, f64) = (480.0, 470.0);

// ---- event queue ----
/// An event that came while the browser was busy is tried again after this long.
pub const BUSY_RETRY: Duration = ms(15);
/// A new window's native handle is looked for this often, this many times.
pub const WINDOW_POLL: Duration = ms(20);
pub const WINDOW_POLLS: u32 = 250;

// ---- pages ----
/// How long a new page may stay hidden while it loads (no white flash), at most.
pub const REVEAL_AFTER: Duration = ms(1500);
/// A new page not there after this gets a loading view; a quicker one just replaces the last page.
pub const LOADING_AFTER: Duration = ms(150);
/// A server that has not answered at `REVEAL_AFTER` is looked at again this often, at most
/// `ANSWER_MAX`: the loading view stays rather than an empty page.
pub const ANSWER_AGAIN: Duration = ms(250);
pub const ANSWER_MAX: Duration = secs(15);
/// How long the last page may stay once the next one is drawing, at most.
pub const COVER_MAX: Duration = ms(400);
/// The next page lies under the last one this long before the last one goes.
pub const COVER_OVERLAP: Duration = Duration::from_millis(50);
/// How often hidden tabs are checked for freezing / discarding.
pub const TICK: Duration = secs(30);
// ---- memory (`crate::memory`) ----
/// Over the limit, the next tab goes this long after the last one (its process has ended then).
pub const MEMORY_AGAIN: Duration = secs(3);
/// A tab just left is not taken for the memory limit (seconds).
pub const MEMORY_MIN_IDLE_S: u64 = 60;
/// A GPU process with this much allocated (MB) is worth restarting; a fresh one takes about 150.
pub const GPU_BIG_MB: u64 = 200;
/// No page may have had a video or canvas for this long (seconds).
pub const GPU_QUIET_S: u64 = 20;
/// Pages get this long to say what they draw.
/// Not while the user moved or typed in Lutra this recently.
pub const GPU_USER_IDLE: Duration = secs(2);
/// A picture stays over the pages this long meanwhile (they are blank for about 0.4 s).
pub const GPU_PICTURE: Duration = ms(1000);
pub const GPU_ASK: Duration = ms(1500);
/// A new tab that turns into a download within this long closes again.
pub const POPUP_DOWNLOAD: Duration = secs(30);

// ---- saving ----
/// The session is written this long after the last change.
pub const SAVE_DELAY: Duration = secs(2);

// ---- search bar, panels ----
/// Focus changes this soon after the search bar opened do not close it.
pub const SEARCH_GRACE: Duration = ms(300);
/// Suggestions in the search bar.
pub const SUGGESTIONS: usize = 8;
/// A downloads panel that just opened by itself survives the page taking focus.
pub const PANEL_GRACE: Duration = ms(800);
/// A page's right-click menu is not closed by the page taking focus this soon after it opened
/// (the right-click itself focuses the page).
pub const MENU_GRACE: Duration = ms(400);
/// How long a confirmation ("복사했습니다") stays.
pub const NOTICE_SHORT: Duration = ms(2500);
/// The open-at-start tab panel ignores the pages' own focus for this long.
pub const START_GRACE: Duration = secs(3);

// ---- downloads ----
/// Progress is redrawn at most this often.
pub const PROGRESS_EVERY: Duration = ms(250);
/// How often a download the engine retried is checked, and how long it may sit without a
/// byte before it counts as failed (the engine can leave a retry hanging with no event).
pub const DOWNLOAD_POLL: Duration = secs(1);
pub const DOWNLOAD_STALL: Duration = secs(20);
/// Closing twice within this long quits although downloads run.
pub const QUIT_CONFIRM: Duration = secs(8);

// ---- picture-in-picture ----
/// A page that never answered may be asked again after this long.
pub const PIP_RETRY: Duration = secs(3);
/// A page's answer counts for this long.
pub const PIP_ANSWER: Duration = secs(5);
/// A new picture-in-picture window (logical px) and its distance from the screen corner.
pub const PIP_SIZE: (f32, f32) = (480.0, 270.0);
pub const PIP_MARGIN: f32 = 16.0;

// ---- floating windows ----
/// A new floating window takes this part of the page area.
pub const FLOAT_PART: f32 = 0.45;
/// Smallest floating window (logical px; as in `float.slint`).
pub const FLOAT_MIN: (f32, f32) = (200.0, 120.0);

// ---- video ----
/// Loaded video kept in memory, per video (MB; the engine's own limit is 150). On YouTube this only
/// drops parts already watched: what is loaded ahead stays the same (measured at 4K and 1080p).
pub const VIDEO_BUFFER_MB: u32 = 50;

// ---- dragging a tab ----
/// Around the tab list, this many px still count as "on the list" (bar padding, panel gap).
pub const LIST_MARGIN: f32 = 16.0;

/// Tab icons shown for a split group in the side list.
pub const GROUP_ICONS: usize = 4;

// ---- extensions ----
/// Largest extension file, unpacked size and file count accepted.
pub const EXT_ZIP_MAX: u64 = 100 << 20;
pub const EXT_UNPACKED_MAX: u64 = 400 << 20;
pub const EXT_CRX_HEAD_MAX: u32 = 1 << 20;
/// How long a new extension gets to set itself up before open pages load again under it.
pub const EXT_SETTLE: Duration = Duration::from_secs(4);
pub const EXT_FILES_MAX: usize = 20_000;
/// Largest release list read from GitHub.
pub const EXT_LIST_MAX: u64 = 8 << 20;
/// An extension's popup before it says how big it is, and how big it may get (logical px).
pub const EXT_POPUP: (f32, f32) = (320.0, 240.0);
pub const EXT_POPUP_MIN: f32 = 60.0;
pub const EXT_POPUP_MAX: (f32, f32) = (800.0, 600.0);
