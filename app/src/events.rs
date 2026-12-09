//! One queue for everything that happens (chrome clicks, page events). Handlers only push;
//! the queue is drained from a zero-delay Slint timer, so nothing runs re-entrantly inside
//! a WebView2 or Slint callback.
use axnox_browser::downloads::State;
use axnox_browser::tabs::TabId;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub enum Ev {
    Back,
    Forward,
    Reload,
    Stop,
    NewTab,
    CloseTab(TabId),
    ActivateTab(TabId),
    MoveTab(TabId, usize),
    PinTab(TabId, bool),
    Command(String, bool),
    /// The main window lost keyboard focus (a click in the page).
    ChromeBlur,
    PlaceTab(TabId, usize, bool),
    RemoveTab(TabId),
    Submit(String),
    Typing(String),
    AddressFocus(bool),
    Menu(String),
    Hole(String, Option<[f32; 4]>),
    ContentChanged,
    /// The tab sidebar's edge was dropped at this width; `true` if it was the slide-in panel.
    SideResized(f32, bool),
    DismissNotice,
    /// A shortcut pressed in the page of this tab.
    Key(TabId, Shortcut),
    /// A shortcut pressed while the keyboard is in the chrome (not in a page).
    ChromeKey(Shortcut),
    Page(TabId, PageEv),
    Dl(DlEv),
    /// A command from the downloads panel (open, folder, pause, resume, cancel, retry, remove, clear, dir, panel).
    DlCmd(String, u64),
    SaveSession,
    /// The window was minimized (true) or brought back (false).
    Minimized(bool),
    Tick,
    /// A split divider (index in the shown list) was dragged to start at this page-area
    /// position; `true` when the mouse was let go.
    Divider(usize, f32, bool),
    /// A split command from a tab's context menu: right, down, ungroup.
    TabSplit(TabId, String),
    /// A tab is dragged over the page at (x, y) page-area px; negative: it left the page.
    TabDragOver(TabId, f32, f32),
    /// A tab was dropped on the page at (x, y) page-area px.
    TabDropPage(TabId, f32, f32),
    /// From a floating window: ready, move, resize:<edge>, moved, dock, close, raise.
    FloatCmd(TabId, String),
    /// The main window moved (floating windows follow it).
    MainMoved,
    /// Another start of the browser (a link clicked in another app) handed these over;
    /// empty: just show the window.
    Remote(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    FocusAddress,
    NextTab,
    PrevTab,
    Reopen,
    TabAt(usize),
    LastTab,
    Settings,
    Compact,
    Downloads,
    SplitRight,
    SplitDown,
    Ungroup,
    Pip,
    /// F11: the whole window, bars hidden
    Fullscreen,
    /// F1: 사용 방법 (axnox://help)
    Help,
}

#[derive(Debug, Clone)]
pub enum PageEv {
    Url(String),
    Title(String),
    Loading(bool),
    History { back: bool, forward: bool },
    /// Ask the page itself whether it can go back / forward (macOS: WebKit has no event).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    CheckHistory,
    NewWindow(String),
    FullScreen(bool),
    Audible(bool),
    FormDirty(bool),
    Focused,
    Ipc(String),
    /// From the picture-in-picture script: found, none, back, close, drag.
    Pip(String),
    /// The site icon as PNG bytes (empty: the page has none).
    Favicon(Vec<u8>),
    /// Shows a new page even if it has not finished loading (fallback timer).
    Reveal,
}

/// What a download did (from the web engine).
#[derive(Debug, Clone)]
pub enum DlEv {
    Started { id: u64, tab: TabId, url: String, path: String, total: Option<u64> },
    Progress { id: u64, received: u64, total: Option<u64> },
    State { id: u64, state: State, reason: String, path: String, received: u64, total: Option<u64> },
    /// Held until the user picks where to save it.
    Ask(u64),
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static HANDLER: RefCell<Option<Box<dyn FnMut(Ev) -> bool>>> = const { RefCell::new(None) };
}

/// `f` returns false when it is busy (e.g. a page is being created and the message loop
/// ran us re-entrantly); the event is then retried a moment later.
pub fn set_handler(f: impl FnMut(Ev) -> bool + 'static) {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(f)));
}

pub fn push(ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    if !SCHEDULED.with(|s| s.replace(true)) {
        slint::Timer::single_shot(std::time::Duration::ZERO, drain);
    }
}

fn drain() {
    SCHEDULED.with(|s| s.set(false));
    loop {
        let Some(ev) = QUEUE.with(|q| q.borrow_mut().pop_front()) else { break };
        let Some(mut h) = HANDLER.with(|h| h.borrow_mut().take()) else {
            // Already running further up the stack: try again shortly.
            QUEUE.with(|q| q.borrow_mut().push_front(ev));
            retry();
            return;
        };
        let done = h(ev.clone());
        HANDLER.with(|slot| *slot.borrow_mut() = Some(h));
        if !done {
            QUEUE.with(|q| q.borrow_mut().push_front(ev));
            retry();
            return;
        }
    }
}

fn retry() {
    if !SCHEDULED.with(|s| s.replace(true)) {
        slint::Timer::single_shot(std::time::Duration::from_millis(15), drain);
    }
}
