//! `layout.json`: which bars sit on which edge of the window and what is in them.
//!
//! Each edge holds a stack of bars (outer first). In JSON an edge is either one bar
//! object or an array of them. Parsing never fails: bad parts are dropped with a
//! Korean warning and the rest is kept, and the tab strip is always reachable.
use serde_json::Value;

pub const LAYOUT_VERSION: u64 = 1;
pub const MIN_BAR: u32 = 24;
pub const MAX_BAR: u32 = 600;
/// Width range of a side bar that holds the tab list (logical px).
/// The tab sidebar's width: when nothing else says, and its limits when dragged.
pub const SIDE_SIZE: u32 = 260;
pub const SIDE_MIN: u32 = 180;
pub const SIDE_MAX: u32 = 480;

/// What dragging the tab sidebar's edge to `width` means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideDrag {
    /// Keep the sidebar, this wide (clamped to SIDE_MIN..=SIDE_MAX).
    Width(u32),
    /// Narrower than SIDE_MIN: the sidebar leaves the layout and only slides in on hover.
    Collapse,
}

pub fn side_drag(width: f32) -> SideDrag {
    if !width.is_finite() || width < SIDE_MIN as f32 {
        SideDrag::Collapse
    } else {
        SideDrag::Width((width.round() as u32).min(SIDE_MAX))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
    pub fn key(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
    /// Left and right bars run top to bottom.
    pub fn vertical(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarMode {
    Fixed,
    Collapsed,
    AutoHide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Tabs,
    Address,
    Back,
    Forward,
    Reload,
    NewTab,
    Panels,
    Spacer,
    Menu,
    /// The downloads button (shown only once something was downloaded).
    Downloads,
    /// The extensions button (shown only once one is installed).
    Extensions,
    /// Opens Lepton's settings page.
    Settings,
}

impl Item {
    pub fn from_key(s: &str) -> Option<Item> {
        Some(match s {
            "tabs" => Item::Tabs,
            "address" => Item::Address,
            "back" => Item::Back,
            "forward" => Item::Forward,
            "reload" => Item::Reload,
            "newtab" => Item::NewTab,
            "panels" => Item::Panels,
            "spacer" => Item::Spacer,
            "menu" => Item::Menu,
            "downloads" => Item::Downloads,
            "extensions" => Item::Extensions,
            "settings" => Item::Settings,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub size: u32,
    pub mode: BarMode,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub top: Vec<Bar>,
    pub bottom: Vec<Bar>,
    pub left: Vec<Bar>,
    pub right: Vec<Bar>,
}

impl Layout {
    /// The default: one sidebar on the left with the toolbar row, the address box, a
    /// "new tab" row and the vertical tab list (Zen/Arc style).
    pub fn default_layout() -> Layout {
        Layout {
            left: vec![Bar {
                size: SIDE_SIZE,
                mode: BarMode::Fixed,
                items: vec![
                    Item::Back,
                    Item::Forward,
                    Item::Reload,
                    Item::Spacer,
                    Item::Extensions,
                    Item::Downloads,
                    Item::Menu,
                    Item::Address,
                    Item::NewTab,
                    Item::Tabs,
                    Item::Settings,
                ],
            }],
            ..Layout::default()
        }
    }

    /// Classic: tab row on top (new tab button right after the last tab), toolbar under it.
    pub fn top_tabs_layout() -> Layout {
        Layout {
            top: vec![
                Bar { size: 40, mode: BarMode::Fixed, items: vec![Item::Tabs, Item::NewTab] },
                Bar {
                    size: 42,
                    mode: BarMode::Fixed,
                    items: vec![Item::Back, Item::Forward, Item::Reload, Item::Address, Item::Extensions, Item::Downloads, Item::Settings, Item::Menu],
                },
            ],
            ..Layout::default()
        }
    }

    /// A built-in layout by name: `"top"` is [`Layout::top_tabs_layout`], anything else the sidebar.
    pub fn preset(name: &str) -> Layout {
        match name {
            "top" => Layout::top_tabs_layout(),
            _ => Layout::default_layout(),
        }
    }

    /// Sets the width of the side bars that hold the tab list (clamped to SIDE_MIN..=SIDE_MAX).
    pub fn with_side_width(&self, w: u32) -> Layout {
        let mut l = self.clone();
        let w = w.clamp(SIDE_MIN, SIDE_MAX);
        for e in [Edge::Left, Edge::Right] {
            for b in l.bars_mut(e) {
                if b.items.contains(&Item::Tabs) {
                    b.size = w;
                }
            }
        }
        l
    }

    /// Compact mode: every bar slides in from its edge only when the mouse touches it.
    pub fn compacted(&self) -> Layout {
        let mut l = self.clone();
        for e in Edge::ALL {
            for b in l.bars_mut(e) {
                b.mode = BarMode::AutoHide;
            }
        }
        l
    }

    pub fn bars(&self, e: Edge) -> &[Bar] {
        match e {
            Edge::Top => &self.top,
            Edge::Bottom => &self.bottom,
            Edge::Left => &self.left,
            Edge::Right => &self.right,
        }
    }

    fn bars_mut(&mut self, e: Edge) -> &mut Vec<Bar> {
        match e {
            Edge::Top => &mut self.top,
            Edge::Bottom => &mut self.bottom,
            Edge::Left => &mut self.left,
            Edge::Right => &mut self.right,
        }
    }

    /// The outermost bar on an edge.
    pub fn bar(&self, e: Edge) -> Option<&Bar> {
        self.bars(e).first()
    }

    pub fn has(&self, item: Item) -> bool {
        Edge::ALL.iter().any(|&e| self.bars(e).iter().any(|b| b.items.contains(&item)))
    }
}

pub fn parse_layout(json: &str) -> (Layout, Vec<String>) {
    let mut warn = Vec::new();
    let root: Value = match serde_json::from_str(json) {
        Ok(Value::Object(m)) => Value::Object(m),
        Ok(_) => {
            warn.push("최상위가 객체가 아니라 기본 레이아웃을 씁니다".into());
            return (Layout::default_layout(), warn);
        }
        Err(e) => {
            warn.push(format!("JSON을 읽지 못해 기본 레이아웃을 씁니다 ({e})"));
            return (Layout::default_layout(), warn);
        }
    };
    if let Some(v) = root.get("version").and_then(Value::as_u64) {
        if v > LAYOUT_VERSION {
            warn.push(format!("더 새 버전({v}) 레이아웃입니다. 아는 항목만 읽습니다"));
        }
    }
    if Edge::ALL.iter().all(|e| root.get(e.key()).is_none()) {
        return (Layout::default_layout(), warn);
    }

    let mut layout = Layout::default();
    let mut seen_tabs = false;
    for e in Edge::ALL {
        let bars: Vec<&Value> = match root.get(e.key()) {
            None | Some(Value::Null) => continue,
            Some(Value::Array(a)) => a.iter().collect(),
            Some(v) => vec![v],
        };
        for (i, v) in bars.into_iter().enumerate() {
            let at = format!("{}[{}]", e.key(), i);
            if let Some(bar) = parse_bar(v, &at, &mut seen_tabs, &mut warn) {
                layout.bars_mut(e).push(bar);
            }
        }
    }
    if !seen_tabs {
        warn.push("탭 목록(tabs)이 없어 위 막대 맨 앞에 넣었습니다".into());
        match layout.top.first_mut() {
            Some(b) => b.items.insert(0, Item::Tabs),
            None => layout.top.push(Bar { size: 36, mode: BarMode::Fixed, items: vec![Item::Tabs] }),
        }
    }
    (layout, warn)
}

fn parse_bar(v: &Value, at: &str, seen_tabs: &mut bool, warn: &mut Vec<String>) -> Option<Bar> {
    let Some(obj) = v.as_object() else {
        warn.push(format!("{at}: 막대는 객체여야 해서 뺐습니다"));
        return None;
    };
    let size = match obj.get("size").and_then(Value::as_u64) {
        None => 40,
        Some(s) => {
            let c = (s.min(u32::MAX as u64) as u32).clamp(MIN_BAR, MAX_BAR);
            if c as u64 != s {
                warn.push(format!("{at}: 크기 {s}는 {MIN_BAR}~{MAX_BAR} 밖이라 {c}로 맞췄습니다"));
            }
            c
        }
    };
    let mode = match obj.get("mode").and_then(Value::as_str) {
        None | Some("fixed") => BarMode::Fixed,
        Some("collapsed") => BarMode::Collapsed,
        Some("autohide") => BarMode::AutoHide,
        Some(m) => {
            warn.push(format!("{at}: 모르는 모드 \"{m}\" — fixed로 씁니다"));
            BarMode::Fixed
        }
    };
    let mut items = Vec::new();
    for it in obj.get("items").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
        let key = it.as_str().unwrap_or("");
        match Item::from_key(key) {
            None => warn.push(format!("{at}: 모르는 부품 \"{key}\"을 뺐습니다")),
            Some(Item::Tabs) if *seen_tabs => warn.push(format!("{at}: 탭 목록은 한 곳에만 둘 수 있어 뺐습니다")),
            Some(item) => {
                if item == Item::Tabs {
                    *seen_tabs = true;
                }
                items.push(item);
            }
        }
    }
    Some(Bar { size, mode, items })
}

/// The layout the window uses: the pack's `layout.json` if there is one, else the preset
/// chosen in settings; compact mode hides every bar until the mouse touches its edge.
pub fn effective(pack: Option<&Layout>, preset: &str, compact: bool, side_width: Option<u32>) -> Layout {
    let mut l = pack.cloned().unwrap_or_else(|| Layout::preset(preset));
    if let Some(w) = side_width {
        l = l.with_side_width(w);
    }
    if compact {
        // the slide-in tab panel is always the narrowest sidebar: it covers as little page as it can
        l.compacted().with_side_width(SIDE_MIN)
    } else {
        l
    }
}

/// One line of parts inside a bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub items: Vec<Item>,
    /// The tab strip draws the new tab button itself (after the last tab, or under the divider).
    pub tabs_plus: bool,
}

impl Row {
    /// Takes the spare length of the bar (tab list, or a row of only spacers).
    pub fn stretches(&self) -> bool {
        self.items.contains(&Item::Tabs) || self.items.iter().all(|&i| i == Item::Spacer)
    }
}

fn small(i: Item) -> bool {
    matches!(i, Item::Back | Item::Forward | Item::Reload | Item::Panels | Item::Menu | Item::Downloads | Item::Extensions | Item::Settings | Item::Spacer)
}

/// How a bar's parts are laid out. A horizontal bar is one row; `newtab` right after `tabs`
/// moves into the tab strip. A vertical bar stacks rows: runs of buttons (and spacers between
/// them) share a row, while the tab list, the address box and "new tab" get a row each;
/// `newtab` next to `tabs` moves into the tab list (its "+ new tab" row under the divider).
pub fn rows(items: &[Item], vertical: bool) -> Vec<Row> {
    if !vertical {
        let mut v = Vec::new();
        let mut plus = false;
        for (i, &it) in items.iter().enumerate() {
            if it == Item::NewTab && i > 0 && items[i - 1] == Item::Tabs {
                plus = true;
                continue;
            }
            v.push(it);
        }
        return vec![Row { items: v, tabs_plus: plus }];
    }
    // `newtab` right before or after `tabs` becomes the "+ new tab" row inside the tab list
    let mut list: Vec<Item> = Vec::new();
    let mut plus = false;
    for (i, &it) in items.iter().enumerate() {
        let next_to_tabs = (i > 0 && items[i - 1] == Item::Tabs) || items.get(i + 1) == Some(&Item::Tabs);
        if it == Item::NewTab && next_to_tabs && !plus {
            plus = true;
            continue;
        }
        list.push(it);
    }
    let items = &list[..];
    let mut out: Vec<Row> = Vec::new();
    let mut run: Vec<Item> = Vec::new();
    let flush = |run: &mut Vec<Item>, out: &mut Vec<Row>| {
        if run.is_empty() {
            return;
        }
        if run.iter().all(|&i| i == Item::Spacer) {
            out.push(Row { items: vec![Item::Spacer], tabs_plus: false });
        } else {
            out.push(Row { items: std::mem::take(run), tabs_plus: false });
        }
        run.clear();
    };
    for &it in items {
        if small(it) {
            run.push(it);
        } else {
            flush(&mut run, &mut out);
            out.push(Row { items: vec![it], tabs_plus: plus && it == Item::Tabs });
        }
    }
    flush(&mut run, &mut out);
    out
}
