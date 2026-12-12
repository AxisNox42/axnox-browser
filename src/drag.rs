//! Where a dragged tab lands: in the Space, among the one-time tabs, or on the page.
//!
//! The tab list can float **over** the page area (compact mode), so "inside the page area"
//! alone does not mean "on the page": the list's own area always wins.
use crate::split::Rect;
use crate::tuning::LIST_MARGIN;

/// The tab list as it is on screen while a tab is dragged (window px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabList {
    pub area: Rect,
    /// Side list (rows) or top strip (columns).
    pub vertical: bool,
    /// Row height, or tab width in the top strip.
    pub step: f32,
    /// Side list: where the Space rows start, the divider starts / ends, the one-time rows start
    /// (inside the scrolled content).
    pub space_y: f32,
    pub divider_y: f32,
    pub divider_h: f32,
    pub temp_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// On the page: split, or a floating window.
    Page,
    /// Row of the Space (saved tabs).
    Space(usize),
    /// Row of the one-time tabs.
    Temporary(usize),
    /// Place in the top strip.
    Strip(usize),
}

impl TabList {
    /// Is the pointer on the list (or the bar around it)?
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let a = self.area;
        let near = |v: f32, from: f32, len: f32| v >= from - LIST_MARGIN && v < from + len + LIST_MARGIN;
        if self.vertical {
            near(x, a.x, a.w)
        } else {
            near(y, a.y, a.h)
        }
    }

    pub fn over_page(&self, page: Rect, x: f32, y: f32) -> bool {
        let inside = x >= page.x && x < page.x + page.w && y >= page.y && y < page.y + page.h;
        inside && !self.holds(x, y)
    }

    /// `at`: where the dragged item starts now, in the list's content (y, or x on top).
    pub fn target(&self, page: Rect, x: f32, y: f32, at: f32) -> Target {
        if self.over_page(page, x, y) {
            return Target::Page;
        }
        let row = |from: f32| if self.step > 0.0 { ((at - from) / self.step).round().max(0.0) as usize } else { 0 };
        if !self.vertical {
            Target::Strip(row(0.0))
        } else if at + self.step / 2.0 < self.divider_y + self.divider_h / 2.0 {
            Target::Space(row(self.space_y))
        } else {
            Target::Temporary(row(self.temp_y))
        }
    }
}
