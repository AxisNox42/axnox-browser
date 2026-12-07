//! `layout.json`: which bars sit on which edge of the window and what is in them.
//!
//! Each edge holds a stack of bars (outer first). In JSON an edge is either one bar
//! object or an array of them. Parsing never fails: bad parts are dropped with a
//! Korean warning and the rest is kept, and the tab strip is always reachable.
use serde_json::Value;

pub const LAYOUT_VERSION: u64 = 1;
pub const MIN_BAR: u32 = 24;
pub const MAX_BAR: u32 = 600;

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
    /// Tab row on top, toolbar under it.
    pub fn default_layout() -> Layout {
        Layout {
            top: vec![
                Bar { size: 36, mode: BarMode::Fixed, items: vec![Item::Tabs, Item::NewTab] },
                Bar {
                    size: 40,
                    mode: BarMode::Fixed,
                    items: vec![Item::Back, Item::Forward, Item::Reload, Item::Address, Item::Menu],
                },
            ],
            ..Layout::default()
        }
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
