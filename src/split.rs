//! Split view: groups of tabs shown side by side, as a binary tree of splits.
//!
//! All sizes are logical pixels. A [`Board`] holds every group; a tab is in at most one group.

use crate::store::{SessionFloat, SessionGroup, SessionNode};
use crate::tabs::TabId;

pub type GroupId = u64;

/// Most panes in one group (tile mode). Simple mode allows two.
pub const MAX_PANES: usize = 6;
/// Smallest pane a divider drag may leave (width, height).
pub const MIN_PANE: (f32, f32) = (240.0, 160.0);
/// Space between panes, where the divider is drawn.
pub const GAP: f32 = 6.0;

/// `Row`: side by side (left | right). `Col`: stacked (top / bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Row,
    Col,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn dir(self) -> Dir {
        match self {
            Side::Left | Side::Right => Dir::Row,
            Side::Top | Side::Bottom => Dir::Col,
        }
    }
    /// The new pane comes first (left or top).
    fn first(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitMode {
    /// Two panes at most.
    Simple,
    /// Split again and again (up to [`MAX_PANES`]).
    Tile,
    /// Splitting makes floating windows instead of panes.
    Float,
}

impl SplitMode {
    pub fn from_key(s: &str) -> SplitMode {
        match s {
            "tile" => SplitMode::Tile,
            "float" => SplitMode::Float,
            _ => SplitMode::Simple,
        }
    }
    pub fn max_panes(self) -> usize {
        match self {
            SplitMode::Simple => 2,
            _ => MAX_PANES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Leaf(TabId),
    /// `ratio`: share of the space (minus the gap) that goes to `a`.
    Split { dir: Dir, ratio: f32, a: Box<Node>, b: Box<Node> },
}

impl Node {
    fn leaves(&self, out: &mut Vec<TabId>) {
        match self {
            Node::Leaf(t) => out.push(*t),
            Node::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }
    fn contains(&self, tab: TabId) -> bool {
        match self {
            Node::Leaf(t) => *t == tab,
            Node::Split { a, b, .. } => a.contains(tab) || b.contains(tab),
        }
    }
    fn leaf_mut(&mut self, tab: TabId) -> Option<&mut Node> {
        match self {
            Node::Leaf(t) if *t == tab => Some(self),
            Node::Leaf(_) => None,
            Node::Split { a, b, .. } => match a.leaf_mut(tab) {
                Some(n) => Some(n),
                None => b.leaf_mut(tab),
            },
        }
    }
    /// Takes `tab` out; its sibling takes the parent's place. None if `self` was that leaf.
    fn without(self, tab: TabId) -> Option<Node> {
        match self {
            Node::Leaf(t) if t == tab => None,
            Node::Leaf(_) => Some(self),
            Node::Split { dir, ratio, a, b } => match (a.without(tab), b.without(tab)) {
                (Some(a), Some(b)) => Some(Node::Split { dir, ratio, a: Box::new(a), b: Box::new(b) }),
                (Some(n), None) | (None, Some(n)) => Some(n),
                (None, None) => None,
            },
        }
    }
    /// First leaf of the subtree next to `tab` (the pane that takes its place when it goes).
    fn sibling_of(&self, tab: TabId) -> Option<TabId> {
        let Node::Split { a, b, .. } = self else { return None };
        let first = |n: &Node| {
            let mut l = vec![];
            n.leaves(&mut l);
            l[0]
        };
        match (a.as_ref(), b.as_ref()) {
            (Node::Leaf(t), other) | (other, Node::Leaf(t)) if *t == tab => Some(first(other)),
            _ => a.sibling_of(tab).or_else(|| b.sibling_of(tab)),
        }
    }
    /// Smallest length this subtree can take along `along`.
    fn min_len(&self, along: Dir, gap: f32) -> f32 {
        match self {
            Node::Leaf(_) => match along {
                Dir::Row => MIN_PANE.0,
                Dir::Col => MIN_PANE.1,
            },
            Node::Split { dir, a, b, .. } if *dir == along => a.min_len(along, gap) + gap + b.min_len(along, gap),
            Node::Split { a, b, .. } => a.min_len(along, gap).max(b.min_len(along, gap)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: GroupId,
    pub root: Node,
    /// The pane with keyboard focus (the active tab while the group is shown).
    pub focus: TabId,
    /// Dual tab: links clicked in the first pane open in the second (two panes only).
    pub linked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitErr {
    /// The group already has as many panes as the mode allows.
    Full,
    /// A tab can't be split with itself.
    Same,
    Missing,
}

/// A divider between the two halves of a split. `path`: from the root, `true` = went into `b`.
#[derive(Debug, Clone, PartialEq)]
pub struct Divider {
    pub path: Vec<bool>,
    pub dir: Dir,
    pub rect: Rect,
}

/// Splits `len` (along one axis) into a, gap, b. Never overlaps, each part ≥ 1 px.
fn cut(len: f32, ratio: f32, gap: f32) -> (f32, f32, f32) {
    let gap = gap.min((len - 2.0).max(0.0));
    let free = (len - gap).max(2.0);
    let a = ((free * ratio).round()).clamp(1.0, free - 1.0);
    (a, gap, free - a)
}

fn halves(r: Rect, dir: Dir, ratio: f32, gap: f32) -> (Rect, Rect, Rect) {
    match dir {
        Dir::Row => {
            let (a, g, b) = cut(r.w, ratio, gap);
            (
                Rect { w: a, ..r },
                Rect { x: r.x + a, w: g, ..r },
                Rect { x: r.x + a + g, w: b, ..r },
            )
        }
        Dir::Col => {
            let (a, g, b) = cut(r.h, ratio, gap);
            (
                Rect { h: a, ..r },
                Rect { y: r.y + a, h: g, ..r },
                Rect { y: r.y + a + g, h: b, ..r },
            )
        }
    }
}

/// Where each pane of a tree goes inside `area` (left/top first).
pub fn pane_rects(root: &Node, area: Rect, gap: f32) -> Vec<(TabId, Rect)> {
    fn walk(n: &Node, r: Rect, gap: f32, out: &mut Vec<(TabId, Rect)>) {
        match n {
            Node::Leaf(t) => out.push((*t, r)),
            Node::Split { dir, ratio, a, b } => {
                let (ra, _, rb) = halves(r, *dir, *ratio, gap);
                walk(a, ra, gap, out);
                walk(b, rb, gap, out);
            }
        }
    }
    let mut out = vec![];
    walk(root, area, gap, &mut out);
    out
}

/// The dividers of a tree inside `area`, parents before children.
pub fn dividers(root: &Node, area: Rect, gap: f32) -> Vec<Divider> {
    fn walk(n: &Node, r: Rect, gap: f32, path: &mut Vec<bool>, out: &mut Vec<Divider>) {
        if let Node::Split { dir, ratio, a, b } = n {
            let (ra, rg, rb) = halves(r, *dir, *ratio, gap);
            out.push(Divider { path: path.clone(), dir: *dir, rect: rg });
            path.push(false);
            walk(a, ra, gap, path, out);
            path.pop();
            path.push(true);
            walk(b, rb, gap, path, out);
            path.pop();
        }
    }
    let mut out = vec![];
    walk(root, area, gap, &mut vec![], &mut out);
    out
}

/// A tab in its own small window. `pip`: picture-in-picture (rect in screen coordinates,
/// always on top); otherwise rect is relative to the main window's client area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Float {
    pub tab: TabId,
    pub rect: Rect,
    pub pip: bool,
}

/// Fits `r` inside `area`: shrinks it if bigger, then pushes it in.
pub fn clamp_inside(r: Rect, area: Rect) -> Rect {
    let w = r.w.min(area.w);
    let h = r.h.min(area.h);
    Rect {
        x: r.x.clamp(area.x, area.x + area.w - w),
        y: r.y.clamp(area.y, area.y + area.h - h),
        w,
        h,
    }
}

/// Keeps a floating window inside `area`, never below the window's own minimum size
/// (`min_w`×`min_h`): when the area is smaller than that, the window is left where it is.
pub fn fit_float(r: Rect, area: Rect, min_w: f32, min_h: f32) -> Rect {
    let r = Rect { w: r.w.max(min_w), h: r.h.max(min_h), ..r };
    if area.w < min_w || area.h < min_h {
        return r;
    }
    clamp_inside(r, area)
}

/// Where a tab dropped at (`x`, `y`) on `pane` goes: an edge (outer 25%) splits that way,
/// the middle (None) shows it in that pane.
pub fn drop_zone(pane: Rect, x: f32, y: f32) -> Option<Side> {
    let l = (x - pane.x) / pane.w;
    let r = 1.0 - l;
    let t = (y - pane.y) / pane.h;
    let b = 1.0 - t;
    let (h, hs) = if l <= r { (l, Side::Left) } else { (r, Side::Right) };
    let (v, vs) = if t <= b { (t, Side::Top) } else { (b, Side::Bottom) };
    let (d, side) = if h <= v { (h, hs) } else { (v, vs) };
    (d < 0.25).then_some(side)
}

/// The part of `pane` a drop zone covers (the drop guide).
pub fn zone_rect(pane: Rect, zone: Option<Side>) -> Rect {
    match zone {
        Some(Side::Left) => Rect { w: pane.w / 2., ..pane },
        Some(Side::Right) => Rect { x: pane.x + pane.w / 2., w: pane.w / 2., ..pane },
        Some(Side::Top) => Rect { h: pane.h / 2., ..pane },
        Some(Side::Bottom) => Rect { y: pane.y + pane.h / 2., h: pane.h / 2., ..pane },
        None => pane,
    }
}

/// The side list's rows: tabs in `order`, with every tab of one group (`key`) in the row
/// where the group first appears.
pub fn rows(order: &[TabId], key: &dyn Fn(TabId) -> Option<GroupId>) -> Vec<Vec<TabId>> {
    let mut out: Vec<Vec<TabId>> = vec![];
    let mut at: Vec<(GroupId, usize)> = vec![];
    for &t in order {
        match key(t) {
            Some(g) => match at.iter().find(|(k, _)| *k == g) {
                Some(&(_, i)) => out[i].push(t),
                None => {
                    at.push((g, out.len()));
                    out.push(vec![t]);
                }
            },
            None => out.push(vec![t]),
        }
    }
    out
}

#[derive(Debug, Default)]
pub struct Board {
    groups: Vec<Group>,
    /// Bottom to top.
    floats: Vec<Float>,
    next: GroupId,
}

impl Board {
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group_of(&self, tab: TabId) -> Option<&Group> {
        self.groups.iter().find(|g| g.root.contains(tab))
    }

    fn group_mut(&mut self, g: GroupId) -> Option<&mut Group> {
        self.groups.iter_mut().find(|x| x.id == g)
    }

    pub fn members(&self, g: GroupId) -> Vec<TabId> {
        let mut out = vec![];
        if let Some(g) = self.groups.iter().find(|x| x.id == g) {
            g.root.leaves(&mut out);
        }
        out
    }

    /// Puts `new` next to `target` on `side`. `new` leaves any group it was in.
    pub fn split(&mut self, target: TabId, new: TabId, side: Side, mode: SplitMode) -> Result<GroupId, SplitErr> {
        if target == new {
            return Err(SplitErr::Same);
        }
        if let Some(g) = self.group_of(target) {
            if self.members(g.id).len() >= mode.max_panes() {
                return Err(SplitErr::Full);
            }
        }
        self.remove(new);
        self.unfloat(new);
        let pair = |old: TabId| {
            let (a, b) = if side.first() { (new, old) } else { (old, new) };
            Node::Split { dir: side.dir(), ratio: 0.5, a: Box::new(Node::Leaf(a)), b: Box::new(Node::Leaf(b)) }
        };
        if let Some(i) = self.groups.iter().position(|g| g.root.contains(target)) {
            let g = &mut self.groups[i];
            if let Some(leaf) = g.root.leaf_mut(target) {
                *leaf = pair(target);
            }
            g.focus = new;
            g.linked = false; // three panes: no "other side" any more
            return Ok(g.id);
        }
        self.next += 1;
        let id = self.next;
        self.groups.push(Group { id, root: pair(target), focus: new, linked: false });
        Ok(id)
    }

    /// Takes `tab` out of its group. Returns the group if it still has two panes or more.
    pub fn remove(&mut self, tab: TabId) -> Option<GroupId> {
        let i = self.groups.iter().position(|g| g.root.contains(tab))?;
        let g = self.groups.remove(i);
        let sibling = g.root.sibling_of(tab);
        let root = g.root.without(tab)?;
        if let Node::Leaf(_) = root {
            return None;
        }
        let focus = if g.focus == tab || !root.contains(g.focus) {
            sibling.unwrap_or(g.focus)
        } else {
            g.focus
        };
        self.groups.insert(i, Group { id: g.id, root, focus, linked: g.linked });
        Some(g.id)
    }

    /// Dissolves a group; its tabs stay open. Returns them (left/top first).
    pub fn ungroup(&mut self, g: GroupId) -> Vec<TabId> {
        let out = self.members(g);
        self.groups.retain(|x| x.id != g);
        out
    }

    /// Dual tab: the two panes of `g`, first (left/top) to second. None with more panes.
    pub fn pair(&self, g: GroupId) -> Option<(TabId, TabId)> {
        match self.members(g)[..] {
            [a, b] => Some((a, b)),
            _ => None,
        }
    }

    /// Turns "links open in the other pane" on or off. False if the group can't have it.
    pub fn set_linked(&mut self, g: GroupId, on: bool) -> bool {
        if self.pair(g).is_none() {
            return false;
        }
        if let Some(g) = self.group_mut(g) {
            g.linked = on;
        }
        true
    }

    /// Puts the two pages in each other's pane; the divider stays where it is.
    pub fn swap(&mut self, g: GroupId) -> bool {
        if self.pair(g).is_none() {
            return false;
        }
        if let Some(Node::Split { a, b, .. }) = self.group_mut(g).map(|g| &mut g.root) {
            std::mem::swap(a, b);
        }
        true
    }

    /// Where a link clicked in `tab` opens, if not in `tab` itself.
    pub fn link_target(&self, tab: TabId) -> Option<TabId> {
        let g = self.group_of(tab).filter(|g| g.linked)?;
        self.pair(g.id).filter(|&(a, _)| a == tab).map(|(_, b)| b)
    }

    /// Every pane whose links open in the other one.
    pub fn link_sources(&self) -> Vec<TabId> {
        self.groups.iter().filter(|g| g.linked).filter_map(|g| Some(self.pair(g.id)?.0)).collect()
    }

    pub fn set_focus(&mut self, tab: TabId) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.root.contains(tab)) {
            g.focus = tab;
        }
    }

    /// Shows `new` in the pane of `old`. False if `old` is in no group.
    pub fn replace(&mut self, old: TabId, new: TabId) -> bool {
        if self.group_of(old).is_none() {
            return false;
        }
        self.remove(new);
        self.unfloat(new);
        let Some(g) = self.groups.iter_mut().find(|g| g.root.contains(old)) else { return false };
        if let Some(leaf) = g.root.leaf_mut(old) {
            *leaf = Node::Leaf(new);
        }
        if g.focus == old {
            g.focus = new;
        }
        true
    }

    /// Moves the divider at `path` so it starts at `pos` (x for side by side, y for stacked),
    /// keeping every pane at least [`MIN_PANE`].
    pub fn set_ratio(&mut self, g: GroupId, path: &[bool], pos: f32, area: Rect, gap: f32) {
        let Some(g) = self.group_mut(g) else { return };
        let mut node = &mut g.root;
        let mut r = area;
        for &right in path {
            let Node::Split { dir, ratio, a, b } = node else { return };
            let (ra, _, rb) = halves(r, *dir, *ratio, gap);
            (node, r) = if right { (b.as_mut(), rb) } else { (a.as_mut(), ra) };
        }
        let Node::Split { dir, ratio, a, b } = node else { return };
        let (start, len) = match dir {
            Dir::Row => (r.x, r.w),
            Dir::Col => (r.y, r.h),
        };
        let free = len - gap;
        if free <= 0.0 {
            return;
        }
        let lo = a.min_len(*dir, gap);
        let hi = free - b.min_len(*dir, gap);
        let want = pos - start;
        let a_len = if lo > hi { free / 2.0 } else { want.clamp(lo, hi) };
        *ratio = a_len / free;
    }

    /// Puts a tab in its own window (on top of the others). It leaves its group.
    pub fn float(&mut self, tab: TabId, rect: Rect, pip: bool) {
        self.remove(tab);
        self.unfloat(tab);
        self.floats.push(Float { tab, rect, pip });
    }

    pub fn unfloat(&mut self, tab: TabId) -> Option<Float> {
        let i = self.floats.iter().position(|f| f.tab == tab)?;
        Some(self.floats.remove(i))
    }

    pub fn floats(&self) -> &[Float] {
        &self.floats
    }

    pub fn float_of(&self, tab: TabId) -> Option<&Float> {
        self.floats.iter().find(|f| f.tab == tab)
    }

    pub fn float_mut(&mut self, tab: TabId) -> Option<&mut Float> {
        self.floats.iter_mut().find(|f| f.tab == tab)
    }

    pub fn raise(&mut self, tab: TabId) {
        if let Some(f) = self.unfloat(tab) {
            self.floats.push(f);
        }
    }

    /// Every tab on screen: the active tab's group (or the active tab), then the floats.
    pub fn visible(&self, active: Option<TabId>) -> Vec<TabId> {
        let mut out = vec![];
        if let Some(a) = active {
            match self.group_of(a) {
                Some(g) => g.root.leaves(&mut out),
                None => out.push(a),
            }
        }
        for f in &self.floats {
            if !out.contains(&f.tab) {
                out.push(f.tab);
            }
        }
        out
    }

    /// Groups and floats for the session file. Tabs that are not saved (`index_of` → None)
    /// are left out; a group left with one pane is not saved. Picture-in-picture is not saved.
    pub fn to_session(&self, index_of: &dyn Fn(TabId) -> Option<usize>) -> (Vec<SessionGroup>, Vec<SessionFloat>) {
        fn conv(n: &Node, index_of: &dyn Fn(TabId) -> Option<usize>) -> Option<SessionNode> {
            match n {
                Node::Leaf(t) => index_of(*t).map(SessionNode::Leaf),
                Node::Split { dir, ratio, a, b } => match (conv(a, index_of), conv(b, index_of)) {
                    (Some(a), Some(b)) => Some(SessionNode::Split { row: *dir == Dir::Row, ratio: *ratio, a: Box::new(a), b: Box::new(b) }),
                    (Some(n), None) | (None, Some(n)) => Some(n),
                    (None, None) => None,
                },
            }
        }
        let groups = self
            .groups
            .iter()
            .filter_map(|g| {
                let root = conv(&g.root, index_of)?;
                if let SessionNode::Leaf(_) = root {
                    return None;
                }
                let focus = index_of(g.focus).or_else(|| first_index(&root))?;
                let linked = g.linked && matches!(&root, SessionNode::Split { a, b, .. } if matches!((&**a, &**b), (SessionNode::Leaf(_), SessionNode::Leaf(_))));
                Some(SessionGroup { root, focus, linked })
            })
            .collect();
        let floats = self
            .floats
            .iter()
            .filter(|f| !f.pip)
            .filter_map(|f| Some(SessionFloat { tab: index_of(f.tab)?, rect: [f.rect.x, f.rect.y, f.rect.w, f.rect.h] }))
            .collect();
        (groups, floats)
    }

    /// Rebuilds groups and floats. Tabs that did not come back (`id_of` → None) are dropped.
    pub fn from_session(groups: &[SessionGroup], floats: &[SessionFloat], id_of: &dyn Fn(usize) -> Option<TabId>) -> Board {
        fn conv(n: &SessionNode, id_of: &dyn Fn(usize) -> Option<TabId>) -> Option<Node> {
            match n {
                SessionNode::Leaf(i) => id_of(*i).map(Node::Leaf),
                SessionNode::Split { row, ratio, a, b } => match (conv(a, id_of), conv(b, id_of)) {
                    (Some(a), Some(b)) => Some(Node::Split {
                        dir: if *row { Dir::Row } else { Dir::Col },
                        ratio: ratio.clamp(0.05, 0.95),
                        a: Box::new(a),
                        b: Box::new(b),
                    }),
                    (Some(n), None) | (None, Some(n)) => Some(n),
                    (None, None) => None,
                },
            }
        }
        let mut b = Board::default();
        for g in groups {
            let Some(root) = conv(&g.root, id_of) else { continue };
            if let Node::Leaf(_) = root {
                continue;
            }
            let mut leaves = vec![];
            root.leaves(&mut leaves);
            // a tab in two groups (hand-edited file): keep the first
            if leaves.iter().any(|t| b.group_of(*t).is_some()) || leaves.len() > MAX_PANES {
                continue;
            }
            let focus = id_of(g.focus).filter(|t| leaves.contains(t)).unwrap_or(leaves[0]);
            b.next += 1;
            let linked = g.linked && leaves.len() == 2;
            b.groups.push(Group { id: b.next, root, focus, linked });
        }
        for f in floats {
            let Some(tab) = id_of(f.tab) else { continue };
            let [x, y, w, h] = f.rect;
            b.float(tab, Rect { x, y, w, h }, false);
        }
        b
    }
}

fn first_index(n: &SessionNode) -> Option<usize> {
    match n {
        SessionNode::Leaf(i) => Some(*i),
        SessionNode::Split { a, .. } => first_index(a),
    }
}
