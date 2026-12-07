//! One queue for everything that happens (chrome clicks, page events). Handlers only push;
//! the queue is drained from a zero-delay Slint timer, so nothing runs re-entrantly inside
//! a WebView2 or Slint callback.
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
    Submit(String),
    Typing(String),
    AddressFocus(bool),
    Menu(String),
    Hole(String, Option<[f32; 4]>),
    ContentChanged,
    /// The tab sidebar's edge was dropped at this width; `true` if it was the slide-in panel.
    SideResized(f32, bool),
    DismissNotice,
    Key(Shortcut),
    Page(TabId, PageEv),
    SaveSession,
    Tick,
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
}

#[derive(Debug, Clone)]
pub enum PageEv {
    Url(String),
    Title(String),
    Loading(bool),
    History { back: bool, forward: bool },
    NewWindow(String),
    FullScreen(bool),
    Audible(bool),
    FormDirty(bool),
    Focused,
    Ipc(String),
    /// The site icon as PNG bytes (empty: the page has none).
    Favicon(Vec<u8>),
    /// Shows a new page even if it has not finished loading (fallback timer).
    Reveal,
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
