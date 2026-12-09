//! The drop guide on macOS: a see-through, click-through borderless window over the page
//! (pages are native views, so the Slint chrome can't draw over them), kept above the main
//! window as its child.
use crate::platform::Hwnd;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::Cell;

thread_local! {
    static GUIDE: Cell<*mut AnyObject> = const { Cell::new(std::ptr::null_mut()) };
    static OWNER: Cell<*mut AnyObject> = const { Cell::new(std::ptr::null_mut()) };
}

unsafe fn guide(owner: *mut AnyObject) -> *mut AnyObject {
    let g = GUIDE.get();
    if !g.is_null() {
        return g;
    }
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
    let alloc: *mut AnyObject = msg_send![class!(NSWindow), alloc];
    // style 0 = borderless, backing 2 = buffered
    let w: *mut AnyObject = msg_send![alloc, initWithContentRect: rect, styleMask: 0usize, backing: 2usize, defer: false];
    if w.is_null() {
        return w;
    }
    let _: () = msg_send![w, setReleasedWhenClosed: false];
    let _: () = msg_send![w, setOpaque: false];
    let _: () = msg_send![w, setHasShadow: false];
    let _: () = msg_send![w, setIgnoresMouseEvents: true];
    // light grey, see-through: reads on dark and light pages alike
    let color: *mut AnyObject = msg_send![class!(NSColor), colorWithCalibratedWhite: 0.85f64, alpha: 0.35f64];
    let _: () = msg_send![w, setBackgroundColor: color];
    GUIDE.set(w);
    let _ = owner;
    w
}

/// Shows the guide over `owner`'s client area at (x, y, w, h) physical pixels.
pub fn show(owner: Hwnd, x: i32, y: i32, w: i32, h: i32) {
    let win = owner.0 as *mut AnyObject;
    let view = owner.1 as *mut AnyObject;
    if win.is_null() || view.is_null() {
        return;
    }
    unsafe {
        let g = guide(win);
        if g.is_null() {
            return;
        }
        let scale: f64 = msg_send![win, backingScaleFactor];
        let (x, y, w, h) = (x as f64 / scale, y as f64 / scale, w.max(1) as f64 / scale, h.max(1) as f64 / scale);
        let bounds: NSRect = msg_send![view, bounds];
        let flipped: bool = msg_send![view, isFlipped];
        let vy = if flipped { y } else { bounds.size.height - y - h };
        let in_view = NSRect::new(NSPoint::new(x, vy), NSSize::new(w, h));
        let nil: *mut AnyObject = std::ptr::null_mut();
        let in_win: NSRect = msg_send![view, convertRect: in_view, toView: nil];
        let on_screen: NSRect = msg_send![win, convertRectToScreen: in_win];
        let _: () = msg_send![g, setFrame: on_screen, display: true];
        if OWNER.get() != win {
            // NSWindowAbove = 1
            let _: () = msg_send![win, addChildWindow: g, ordered: 1isize];
            OWNER.set(win);
        }
        let _: () = msg_send![g, orderFront: nil];
    }
}

pub fn hide() {
    let g = GUIDE.get();
    if g.is_null() {
        return;
    }
    unsafe {
        let nil: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![g, orderOut: nil];
    }
}
