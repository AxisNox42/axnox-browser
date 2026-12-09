//! The "drop here to split" guide: a see-through window on Windows. Not drawn on macOS yet.
use crate::platform::Hwnd;

pub fn show(_owner: Hwnd, _x: i32, _y: i32, _w: i32, _h: i32) {}
pub fn hide() {}
