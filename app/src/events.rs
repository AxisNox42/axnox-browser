//! One queue for everything that happens (chrome clicks, page events). Handlers only push;
//! the queue is drained from a zero-delay Slint timer, so nothing runs re-entrantly inside
//! a WebView2 or Slint callback.
use lepton::downloads::State;
use lepton::drag::TabList;
use lepton::keys::Shortcut;
use lepton::menus::{Cmd, TabCmd};
use lepton::tabs::TabId;
use lepton::tuning::BUSY_RETRY;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

pub type WinId = u64;

#[derive(Debug, Clone)]
pub enum Ev {
    OpenWindow { private: bool },
    CloseWindow(WinId),
    QuitAll,
    Back,
    Forward,
    Reload,
    Stop,
    NewTab,
    CloseTab(TabId),
    ActivateTab(TabId),
    ToggleMute(TabId),
    AddFolder,
    ToggleFolder(u64),
    RenameFolder(u64, String),
    RemoveFolder(u64),
    TabMenuOpening(lepton::menus::TabState),
    TabMenuPick(TabId, usize),
    /// The X of a split group's row: every pane's tab.
    CloseGroup(TabId),
    ClearTemporary,
    /// Work put off until everything that came in at once has been handled (see [`drain`]).
    Flush,
    Command(String, bool),
    /// The main window lost keyboard focus (a click in the page).
    ChromeBlur,
    /// Another app came to the front (`cursor.rs`; sent wherever the keyboard was).
    LeftFront,
    /// A mouse button went down on a page (window logical px), also when the page already had
    /// the keyboard and so takes no new focus.
    PagePress(f32, f32),
    EditAddress,
    Typing(String),
    AddressFocus(bool),
    Menu(Cmd),
    /// A row of the main menu, as it is drawn now.
    MenuPick(usize),
    TabMenu(TabId, TabCmd),
    /// A row of a page's right-click menu.
    PageMenuPick(usize),
    /// ↑ ↓ Enter in it ("up", "down", "enter").
    PageMenuKey(String),
    PageMenuClosed,
    /// a mouse button went down somewhere while the page menu is open (window logical px)
    PageMenuPress(f32, f32),
    /// The find bar (drawn by the browser when the engine has none): its text was edited,
    /// ↑ / ↓ (Enter, Shift+Enter), or it closed.
    FindText(String),
    FindStep(bool),
    FindClosed,
    OpenNotices,
    Hole(String, Option<[f32; 4]>),
    /// The next step of a compact panel's slide.
    SlideStep,
    /// Next step of putting a loading view over the last page (switch number, drop the pages).
    CoverPicture(u32, bool),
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
    /// A command from the downloads panel.
    DlCmd(crate::DlCmd, u64),
    SaveSession,
    /// The window was minimized (true) or brought back (false).
    Minimized(bool),
    Tick,
    /// Time to look at how much memory is used.
    Memory,
    /// The engine's GPU process (its id) can start over: no page needs what it holds.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    GpuRestart(u32),
    /// The new one has drawn by now.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    GpuRestarted,
    /// A split divider (index in the shown list) was dragged to start at this page-area
    /// position; `true` when the mouse was let go.
    Divider(usize, f32, bool),
    /// A button on the divider.
    Dual(crate::DualCmd),
    TabDrag(TabDrag),
    TabDrop(TabDrag),
    TabDragCancel,
    FloatCmd(TabId, FloatCmd),
    /// The main window moved (floating windows follow it).
    MainMoved,
    Ext(ExtEv),
    /// A row of the toolbar's extension list (-1: manage them).
    ExtPick(i32),
    /// Another start of the browser (a link clicked in another app) handed these over;
    /// empty: just show the window. The sender tells that start they are open (see `single`);
    /// dropped unused, it opens them itself.
    Remote(Vec<String>, Option<std::sync::mpsc::Sender<()>>),
    /// The downloadable engine's state, from its worker thread.
    Engine(lepton::engine_pkg::State),
    /// The engine banner / settings card.
    EngineCmd(crate::browser::engine::EngineCmd),
}

/// A tab being dragged over the window.
#[derive(Debug, Clone, Copy)]
pub struct TabDrag {
    pub id: TabId,
    pub list: TabList,
    /// The pointer, window px.
    pub x: f32,
    pub y: f32,
    /// Where the dragged item starts in the list's content.
    pub at: f32,
}

/// From a floating window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatCmd {
    /// The native window exists.
    Ready,
    /// The header was pressed: the window follows the mouse.
    Move,
    /// An edge was pressed (1 left, 2 right, 3 top, 4 top-left, 5 top-right, 6 bottom, 7
    /// bottom-left, 8 bottom-right: the order of Windows' WMSZ_* codes).
    Resize(i32),
    Moved,
    Dock,
    Close,
    Raise,
}

/// From the picture-in-picture script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipMsg {
    Found,
    None,
    Back,
    Close,
    Drag,
}

impl PipMsg {
    /// Any site can send these: only the known words count.
    pub fn parse(s: &str) -> Option<PipMsg> {
        Some(match s {
            "found" => PipMsg::Found,
            "none" => PipMsg::None,
            "back" => PipMsg::Back,
            "close" => PipMsg::Close,
            "drag" => PipMsg::Drag,
            _ => return None,
        })
    }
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
    /// The page wants a new window at this URL. With a `Popup` the new page can be connected to
    /// the one that asked (`window.opener`).
    NewWindow(String, Option<std::rc::Rc<crate::webview::Popup>>),
    /// The page closed itself (`window.close()`).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    CloseWindow,
    FullScreen(bool),
    Audible(bool),
    FormDirty(bool),
    /// How far down the page was as it left the screen.
    Scrolled(f64),
    Focused,
    Ipc(String),
    Pip(PipMsg),
    /// "추가" on this page of the Chrome Web Store.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    StoreAdd(String),
    /// From an extension's popup: its size, or Esc.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    ExtPopup(String),
    /// The site icon as PNG bytes (empty: the page has none).
    Favicon(Vec<u8>),
    /// Shows a new page even if it has not finished loading (fallback timer).
    Reveal,
    /// The page takes a while: time for a loading view.
    Slow,
    /// A page shown aside while the last one stays has drawn (or took too long), with the number of the switch.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Painted(u32),
    /// A right-click: the browser draws the menu (Windows; WebKit shows its own).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Menu(std::rc::Rc<crate::webview::PageMenu>),
    /// A mouse gesture was drawn on the page.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    Gesture(lepton::gesture::Action),
    /// Dual tab: a link of the first pane, to open in the second.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    DualLink(String),
    /// A link to open in a new tab (Ctrl+click, middle click); `true`: and go to it.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    OpenLink(String, bool),
    /// A capture of the page as PNG (empty: it failed); `true`: for the clipboard.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Captured(Vec<u8>, bool),
    /// Find in page: the match shown (1-based, 0: none) of how many.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    Found(i32, i32),
    /// Find in page: a click in the page wiped the highlights.
    #[cfg_attr(not(feature = "cef"), allow(dead_code))]
    FindPress,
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

/// About extensions, from the engine or another thread.
#[derive(Debug, Clone)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum ExtEv {
    /// What the engine has: (id, enabled).
    Listed(Vec<(String, bool)>),
    /// One was fetched and unpacked, or why not.
    Staged(Result<Staged, String>),
    /// The engine took one in (its id), or why not.
    Added(Result<String, String>),
    Removed,
    /// The one that was added or turned on has had time to set up.
    Settled,
    /// The newest version of a store one (empty: unknown).
    Latest(String, String),
}

/// An unpacked extension that is not installed yet.
#[derive(Debug, Clone)]
pub struct Staged {
    pub key: Option<String>,
    pub tag: String,
    pub dir: std::path::PathBuf,
    pub manifest: lepton::extensions::Manifest,
}

type Queued = (Option<WinId>, Ev);
type Handler = Box<dyn FnMut(Option<WinId>, Ev) -> Result<(), Queued>>;

thread_local! {
    static QUEUE: RefCell<VecDeque<Queued>> = const { RefCell::new(VecDeque::new()) };
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// `f` gives the event back when it is busy (e.g. a page is being created and the message
/// loop ran us re-entrantly); it is then retried a moment later.
pub fn set_handler(f: impl FnMut(Option<WinId>, Ev) -> Result<(), Queued> + 'static) {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(f)));
}

pub fn push(ev: Ev) {
    push_for(None, ev);
}

pub fn push_win(win: WinId, ev: Ev) {
    push_for(Some(win), ev);
}

fn push_for(win: Option<WinId>, ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back((win, ev)));
    if !SCHEDULED.with(|s| s.replace(true)) {
        slint::Timer::single_shot(std::time::Duration::ZERO, drain);
    }
}

/// Handles everything that is waiting, then one `Flush`: screen updates several events asked
/// for happen once.
fn drain() {
    SCHEDULED.with(|s| s.set(false));
    let mut flush = false;
    loop {
        let (win, ev) = match QUEUE.with(|q| q.borrow_mut().pop_front()) {
            Some(item) => item,
            None if flush => (None, Ev::Flush),
            None => break,
        };
        flush = !matches!(ev, Ev::Flush);
        let Some(mut h) = HANDLER.with(|h| h.borrow_mut().take()) else {
            // Already running further up the stack: try again shortly.
            QUEUE.with(|q| q.borrow_mut().push_front((win, ev)));
            retry();
            return;
        };
        let busy = h(win, ev);
        HANDLER.with(|slot| *slot.borrow_mut() = Some(h));
        if let Err(item) = busy {
            QUEUE.with(|q| q.borrow_mut().push_front(item));
            retry();
            return;
        }
    }
}

fn retry() {
    if !SCHEDULED.with(|s| s.replace(true)) {
        slint::Timer::single_shot(BUSY_RETRY, drain);
    }
}

impl Ev {
    /// What the log file gets: enough to follow what happened, without what the user typed,
    /// full addresses (sign-in links carry tokens), page titles or file contents. None: not
    /// logged (too frequent).
    pub fn log_line(&self) -> Option<String> {
        let site = crate::chrome::icon_key;
        Some(match self {
            Ev::Hole(..) | Ev::SlideStep | Ev::ContentChanged | Ev::Typing(_) | Ev::Tick | Ev::Memory | Ev::Flush | Ev::TabDrag(_) | Ev::MainMoved => return None,
            Ev::Dl(DlEv::Progress { .. }) | Ev::Divider(..) => return None,
            Ev::Engine(lepton::engine_pkg::State::Downloading { .. }) => return None,
            Ev::Command(_, new) => format!("Command(new tab: {new})"),
            Ev::FindText(t) => format!("FindText({} chars)", t.chars().count()),
            Ev::Remote(urls, _) => format!("Remote({})", urls.len()),
            Ev::Dl(DlEv::Started { id, tab, url, .. }) => format!("Dl Started({id}, tab {tab}, {})", site(url)),
            Ev::Dl(DlEv::State { id, state, reason, .. }) => format!("Dl State({id}, {state:?}, {reason})"),
            Ev::Ext(ExtEv::Listed(v)) => format!("Ext Listed {}", v.len()),
            Ev::Ext(ExtEv::Staged(r)) => format!("Ext Staged {:?}", r.as_ref().map(|s| &s.key)),
            Ev::Page(id, pe) => match pe {
                PageEv::Url(u) => format!("Page({id}, Url {})", site(u)),
                PageEv::Title(_) => format!("Page({id}, Title)"),
                PageEv::NewWindow(u, p) => format!("Page({id}, NewWindow {}, popup: {})", site(u), p.is_some()),
                PageEv::OpenLink(u, front) => format!("Page({id}, OpenLink {}, front: {front})", site(u)),
                PageEv::Ipc(_) => format!("Page({id}, Ipc)"),
                PageEv::Favicon(b) => format!("Page({id}, Favicon {} bytes)", b.len()),
                PageEv::Captured(b, copy) => format!("Page({id}, Captured {} bytes, copy: {copy})", b.len()),
                PageEv::Found(at, of) => format!("Page({id}, Found {at}/{of})"),
                pe => format!("Page({id}, {pe:?})"),
            },
            ev => format!("{ev:?}"),
        })
    }
}
