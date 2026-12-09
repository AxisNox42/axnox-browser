//! Floating windows and picture-in-picture: Windows-only for now (macOS in a later version).
//! Same surface as the Windows module; `open` says it is not available.
use crate::platform::Hwnd;
use crate::FloatWindow;
use axnox_browser::split::Rect;
use axnox_browser::tabs::TabId;
use slint::ComponentHandle;

pub const INSET: f32 = 4.0;
pub const MIN_W: f32 = 200.0;
pub const MIN_H: f32 = 120.0;

pub fn default_rect(area: Rect) -> Rect {
    let (w, h) = (area.w * 0.45, area.h * 0.45);
    Rect { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h }
}

pub fn pip_default_rect(work: Rect) -> Rect {
    Rect { x: work.x + work.w - 480.0 - 16.0, y: work.y + work.h - 270.0 - 16.0, w: 480.0, h: 270.0 }
}

pub fn work_area(_h: Hwnd, _scale: f32) -> Rect {
    Rect { x: 0., y: 0., w: 1280., h: 800. }
}

pub struct FloatWin {
    pub ui: FloatWindow,
    pub pip: bool,
}

impl FloatWin {
    pub fn open(_tab: TabId, _title: &str, _pip: bool) -> Result<FloatWin, String> {
        Err("떠 있는 창과 PIP는 아직 Mac에서 쓸 수 없습니다".into())
    }
    pub fn when_ready(&self, _tab: TabId) {}
    pub fn hwnd(&self) -> Option<Hwnd> {
        crate::platform::main_hwnd(self.ui.window())
    }
    pub fn scale(&self) -> f32 {
        self.ui.window().scale_factor()
    }
    pub fn set_rect_px(&self, x: i32, y: i32, w: i32, h: i32) {
        let win = self.ui.window();
        win.set_position(slint::PhysicalPosition::new(x, y));
        win.set_size(slint::PhysicalSize::new(w.max(1) as u32, h.max(1) as u32));
    }
    pub fn rect_px(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
    pub fn page_px(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
    pub fn attach(&self, _main: Hwnd) {}
    pub fn start_drag(&self, _edge: Option<i32>) {}
    pub fn front(&self) {}
}
