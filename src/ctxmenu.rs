//! What a page's right-click menu holds. The web engine says what was clicked and which of its
//! own commands fit (copy image, paste, spelling...); this decides which rows are shown, in
//! what order, with which words. Engine commands run in the engine; the rest is the browser's.
use crate::omnibox::{resolve_input, SearchEngine};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Page,
    Image,
    Selection,
    Audio,
    Video,
}

/// What was right-clicked.
#[derive(Debug, Clone, Default)]
pub struct Target {
    pub kind: Kind,
    /// A text field or editable area.
    pub editable: bool,
    pub link: Option<String>,
    /// Image / video / audio address.
    pub src: Option<String>,
    pub selection: Option<String>,
    /// The page's address (as shown in the address bar).
    pub page: String,
    /// One of the browser's own pages.
    pub internal: bool,
    /// Mouse gestures on this website: turned off here? None: no such row.
    pub gestures_off: Option<bool>,
    /// Recoloring this website dark: turned off here? None: no such row.
    pub dark_off: Option<bool>,
    /// "듀얼탭으로 열기" fits this page (it is alone, or the first of two panes).
    pub dual: bool,
}

/// One of the engine's own menu commands.
#[derive(Debug, Clone, Default)]
pub struct EngineItem {
    pub id: i32,
    pub name: String,
    pub label: String,
    pub enabled: bool,
    /// For on/off items (loop, controls).
    pub checked: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageCmd {
    /// Run the engine command with this id.
    Engine(i32),
    OpenTab(String),
    /// A new tab behind the one on screen.
    OpenBehind(String),
    OpenRight(String),
    /// Beside this page, and the links after it too (dual tab).
    OpenDual(String),
    OpenFloat(String),
    /// Search with this image (its address).
    Lens(String),
    Search(String),
    Copy(String),
    Back,
    Forward,
    Reload,
    CaptureCopy,
    CaptureSave,
    Pip,
    /// Mouse gestures on this website: off, or on again.
    SiteGestures,
    /// Recoloring this website dark: off, or on again.
    SiteDark,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub cmd: PageCmd,
    pub label: String,
    pub keys: String,
    /// A line above this row.
    pub gap: bool,
    pub enabled: bool,
    /// A switch that is on now (drawn with a check mark).
    pub checked: bool,
}

/// The page's back / forward state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Nav {
    pub back: bool,
    pub forward: bool,
}

/// Engine commands the browser shows itself, with its own words and keys.
const KNOWN: &[(&str, &str, &str)] = &[
    ("copyLinkLocation", "링크 주소 복사", ""),
    ("saveLinkAs", "링크 저장", ""),
    ("copyImage", "이미지 복사", ""),
    ("saveImageAs", "이미지 저장", ""),
    ("copyImageLocation", "이미지 주소 복사", ""),
    ("loop", "반복 재생", ""),
    ("showAllControls", "컨트롤 보이기", ""),
    ("copyVideoFrame", "지금 장면 복사", ""),
    ("saveMediaAs", "저장", ""),
    ("saveVideoFrameAs", "지금 장면 저장", ""),
    ("undo", "실행 취소", "Ctrl+Z"),
    ("redo", "다시 실행", "Ctrl+Y"),
    ("cut", "잘라내기", "Ctrl+X"),
    ("copy", "복사", "Ctrl+C"),
    ("paste", "붙여넣기", "Ctrl+V"),
    ("pasteAndMatchStyle", "서식 없이 붙여넣기", "Ctrl+Shift+V"),
    ("selectAll", "모두 선택", "Ctrl+A"),
    ("emoji", "이모지", "Win+."),
    ("saveAs", "다른 이름으로 저장", "Ctrl+S"),
    ("print", "인쇄", "Ctrl+P"),
    ("viewPageSource", "페이지 소스 보기", "Ctrl+U"),
    ("inspectElement", "검사", "Ctrl+Shift+I"),
];

/// Engine commands that are left out: the browser has its own (opening links and images,
/// navigation, picture-in-picture), or they belong to Edge (share, web capture, QR code,
/// read aloud, collections) and do nothing useful here.
const LEFT_OUT: &[&str] = &[
    "openLinkInNewWindow",
    "openLinkInNewTab",
    "openImageInNewWindow",
    "openImageInNewTab",
    "back",
    "forward",
    "reload",
    "pictureInPicture",
    "share",
    "webCapture",
    "createQrCode",
    "readAloud",
    "addToCollections",
    "copyLinkToHighlight",
    "openLinkInIncognitoWindow",
    "openLinkInProfile",
    "searchWebFor",
    "searchImageWithLens",
    "magnifyImage",
    // Chromium's (CEF): password import, spelling language options
    "importPasswords",
    "openMediaInNewTab",
    "copyMediaLocation",
    "spellCheckOptions",
];

/// Edge rows the engine names only "other": password import, writing direction, voice
/// typing (Edge features that need Edge). Matched by the start of the engine's words.
const LEFT_OUT_LABELS: &[&str] = &["암호 가져오기", "Import passwords", "쓰기 방향", "Writing direction", "기타 도구", "More tools"];

fn left_out(it: &EngineItem) -> bool {
    LEFT_OUT.contains(&it.name.as_str()) || LEFT_OUT_LABELS.iter().any(|l| it.label.starts_with(l))
}

fn keys(k: &str, mac: bool) -> String {
    if mac {
        k.replace("Ctrl+Shift+", "⇧⌘").replace("Ctrl+", "⌘").replace("Win+.", "")
    } else {
        k.to_string()
    }
}

/// Up to `max` characters, with "…" when cut.
pub fn short(s: &str, max: usize) -> String {
    let one_line: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        one_line
    } else {
        format!("{}…", one_line.chars().take(max).collect::<String>())
    }
}

/// An address the selected text stands for (`example.com/a`, `https://…`), if it is one.
pub fn as_address(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) {
        return None;
    }
    let probe = SearchEngine { name: String::new(), template: "search:{q}".into() };
    let url = resolve_input(t, &probe);
    (!url.starts_with("search:") && (url.starts_with("http://") || url.starts_with("https://"))).then_some(url)
}

fn web(u: &Option<String>) -> Option<&str> {
    u.as_deref().filter(|u| u.starts_with("http://") || u.starts_with("https://"))
}

struct Menu<'a> {
    items: &'a [EngineItem],
    used: Vec<i32>,
    groups: Vec<Vec<Row>>,
    mac: bool,
}

impl Menu<'_> {
    fn group(&mut self) {
        if self.groups.last().is_none_or(|g| !g.is_empty()) {
            self.groups.push(vec![]);
        }
    }
    fn add(&mut self, cmd: PageCmd, label: impl Into<String>, k: &str, enabled: bool) {
        if self.groups.is_empty() {
            self.groups.push(vec![]);
        }
        let row = Row { cmd, label: label.into(), keys: keys(k, self.mac), gap: false, enabled, checked: false };
        self.groups.last_mut().unwrap().push(row);
    }
    /// The engine command `name`, if the engine offers it here.
    fn engine(&mut self, name: &str) -> bool {
        let Some(it) = self.items.iter().find(|i| i.name == name && !self.used.contains(&i.id)) else { return false };
        let (_, label, k) = KNOWN.iter().find(|(n, ..)| *n == name).copied().unwrap_or((name, "", ""));
        let label = if label.is_empty() { clean(&it.label) } else { label.to_string() };
        self.used.push(it.id);
        self.add(PageCmd::Engine(it.id), label, k, it.enabled);
        if it.checked == Some(true) {
            if let Some(r) = self.groups.last_mut().and_then(|g| g.last_mut()) {
                r.checked = true;
            }
        }
        true
    }
    fn finish(self) -> Vec<Row> {
        let mut out = vec![];
        for g in self.groups.into_iter().filter(|g| !g.is_empty()) {
            let first = out.len();
            out.extend(g);
            if first > 0 {
                out[first].gap = true;
            }
        }
        out
    }
}

/// The engine's own words, without its keyboard marks (`&Copy` → `Copy`, `저장(&S)` → `저장`).
fn clean(label: &str) -> String {
    let mut s = label.replace("&&", "\u{0}");
    // Korean, Japanese, ... menus put the mark in brackets after the words
    while let Some(i) = s.find("(&") {
        match s[i..].char_indices().nth(3) {
            Some((n, ')')) => s.replace_range(i..i + n + 1, ""),
            _ => break,
        }
    }
    s.replace('&', "").replace('\u{0}', "&").trim_end().to_string()
}

/// The rows of the menu, top to bottom. `engine_name`: the search engine (for "검색").
pub fn build(t: &Target, items: &[EngineItem], nav: Nav, engine_name: &str, mac: bool) -> Vec<Row> {
    let mut m = Menu { items, used: vec![], groups: vec![], mac };
    let selection = t.selection.as_deref().map(str::trim).filter(|s| !s.is_empty());

    // spelling suggestions come first in a text field (engine items before its undo/cut)
    if t.editable {
        let first_edit = items.iter().position(|i| KNOWN.iter().any(|(n, ..)| *n == i.name)).unwrap_or(0);
        for it in &items[..first_edit] {
            if !left_out(it) && !it.label.is_empty() {
                m.used.push(it.id);
                m.add(PageCmd::Engine(it.id), clean(&it.label), "", it.enabled);
            }
        }
        m.group();
    }

    if let Some(link) = t.link.as_deref() {
        let web_link = link.starts_with("http://") || link.starts_with("https://") || link.starts_with("file:");
        if web_link {
            m.add(PageCmd::OpenTab(link.into()), "새 탭에서 열기", "", true);
            m.add(PageCmd::OpenBehind(link.into()), "뒤에서 열기", "", true);
            m.add(PageCmd::OpenRight(link.into()), "오른쪽에 나란히 열기", "", true);
            if t.dual {
                m.add(PageCmd::OpenDual(link.into()), "듀얼탭으로 열기", "", true);
            }
            m.add(PageCmd::OpenFloat(link.into()), "떠 있는 창으로 열기", "", true);
            m.group();
        }
        if !m.engine("copyLinkLocation") {
            m.add(PageCmd::Copy(link.into()), "링크 주소 복사", "", true);
        }
        m.engine("saveLinkAs");
        m.group();
    }

    match t.kind {
        Kind::Image => {
            m.engine("copyImage");
            m.engine("saveImageAs");
            if !m.engine("copyImageLocation") {
                if let Some(src) = web(&t.src) {
                    m.add(PageCmd::Copy(src.into()), "이미지 주소 복사", "", true);
                }
            }
            if let Some(src) = web(&t.src) {
                m.group();
                m.add(PageCmd::OpenTab(src.into()), "새 탭에서 이미지 열기", "", true);
                m.add(PageCmd::Lens(src.into()), "이 이미지로 검색", "", true);
            }
            m.group();
        }
        Kind::Video | Kind::Audio => {
            if t.kind == Kind::Video {
                m.add(PageCmd::Pip, "PIP로 보기", "", true);
            }
            m.engine("loop");
            m.engine("showAllControls");
            m.engine("copyVideoFrame");
            m.engine("saveVideoFrameAs");
            m.engine("saveMediaAs");
            if let Some(src) = web(&t.src) {
                let what = if t.kind == Kind::Video { "동영상 주소 복사" } else { "소리 주소 복사" };
                m.add(PageCmd::Copy(src.into()), what, "", true);
            }
            m.group();
        }
        _ => {}
    }

    if let Some(sel) = selection {
        if !t.editable {
            if !m.engine("copy") {
                m.add(PageCmd::Copy(sel.into()), "복사", &keys("Ctrl+C", false), true);
            }
        }
        if let Some(url) = as_address(sel) {
            m.add(PageCmd::OpenTab(url), format!("{} 열기", short(sel, 24)), "", true);
        }
        let label = if engine_name.is_empty() {
            format!("\"{}\" 검색", short(sel, 20))
        } else {
            format!("{engine_name}에서 \"{}\" 검색", short(sel, 20))
        };
        m.add(PageCmd::Search(sel.into()), label, "", true);
        m.group();
    }

    if t.editable {
        m.engine("undo");
        m.engine("redo");
        m.group();
        for n in ["cut", "copy", "paste", "pasteAndMatchStyle", "selectAll"] {
            m.engine(n);
        }
        m.engine("emoji");
        m.group();
    }

    // the page itself: clicked on nothing in particular
    let bare = t.kind == Kind::Page && t.link.is_none() && !t.editable && selection.is_none();
    if bare {
        let (b, f, r) = if mac { ("⌘[", "⌘]", "⌘R") } else { ("Alt+←", "Alt+→", "Ctrl+R") };
        m.add(PageCmd::Back, "뒤로", b, nav.back);
        m.add(PageCmd::Forward, "앞으로", f, nav.forward);
        m.add(PageCmd::Reload, "새로 고침", r, true);
        m.group();
        if !t.internal {
            m.add(PageCmd::Copy(t.page.clone()), "페이지 주소 복사", "", true);
            m.engine("saveAs");
            m.engine("print");
            m.group();
            m.add(PageCmd::CaptureCopy, "보이는 화면 캡처해 복사", "", true);
            m.add(PageCmd::CaptureSave, "보이는 화면 캡처해 저장", "", true);
            m.group();
            if let Some(off) = t.gestures_off {
                m.add(PageCmd::SiteGestures, crate::menus::site_gestures(off), "", true);
            }
            if let Some(off) = t.dark_off {
                m.add(PageCmd::SiteDark, crate::menus::site_dark(off), "", true);
            }
            m.group();
            m.engine("viewPageSource");
        }
    }
    m.group();

    // the rest the engine offers here (extensions' own rows and anything new)
    let rest: Vec<&EngineItem> = items
        .iter()
        .filter(|i| !m.used.contains(&i.id) && !left_out(i) && !KNOWN.iter().any(|(n, ..)| *n == i.name))
        .filter(|i| !i.label.is_empty())
        .collect();
    for it in rest {
        m.add(PageCmd::Engine(it.id), clean(&it.label), "", it.enabled);
    }
    m.group();
    if !t.internal {
        m.engine("inspectElement");
    }
    m.finish()
}
