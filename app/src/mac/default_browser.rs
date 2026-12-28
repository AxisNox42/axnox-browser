//! Default browser on macOS: the bundle declares http/https and HTML files in Info.plist
//! (`tools/build-mac.sh`); asking to become the default goes through Launch Services, which
//! shows the system's own confirmation. Links reach a running app as the `application:openURLs:`
//! Apple Event, which winit doesn't handle: the method is added to its app delegate here.
use crate::events::{push, Ev};
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_foundation::NSString;
use std::ffi::c_void;

const BUNDLE_ID: &str = "com.axnox.browser";

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn LSCopyDefaultHandlerForURLScheme(scheme: *const c_void) -> *const c_void;
    fn LSSetDefaultHandlerForURLScheme(scheme: *const c_void, bundle: *const c_void) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

fn ns(s: &str) -> objc2::rc::Retained<NSString> {
    NSString::from_str(s)
}

pub fn register() -> Result<(), String> {
    Ok(())
}

pub fn unregister() {}

pub fn is_default() -> bool {
    unsafe {
        let scheme = ns("https");
        let h = LSCopyDefaultHandlerForURLScheme(objc2::rc::Retained::as_ptr(&scheme) as *const c_void);
        if h.is_null() {
            return false;
        }
        let id = (*(h as *const NSString)).to_string();
        CFRelease(h);
        id.eq_ignore_ascii_case(BUNDLE_ID)
    }
}

/// Asks macOS to make this app the default browser (it confirms with the user).
pub fn open_settings() {
    let id = ns(BUNDLE_ID);
    for s in ["http", "https"] {
        let scheme = ns(s);
        unsafe {
            LSSetDefaultHandlerForURLScheme(
                objc2::rc::Retained::as_ptr(&scheme) as *const c_void,
                objc2::rc::Retained::as_ptr(&id) as *const c_void,
            );
        }
    }
}

extern "C-unwind" fn open_urls(_this: *mut AnyObject, _cmd: Sel, _app: *mut AnyObject, urls: *mut AnyObject) {
    if urls.is_null() {
        return;
    }
    let mut out = Vec::new();
    unsafe {
        let n: usize = msg_send![urls, count];
        for i in 0..n {
            let u: *mut AnyObject = msg_send![urls, objectAtIndex: i];
            if u.is_null() {
                continue;
            }
            let s: *mut NSString = msg_send![u, absoluteString];
            if !s.is_null() {
                out.push((*s).to_string());
            }
        }
    }
    if !out.is_empty() {
        push(Ev::Remote(out, None));
    }
}

/// Adds `application:openURLs:` to the app delegate. Call after the event loop exists and
/// before it runs, so a link that started the app is not lost.
pub fn install_url_handler() {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![app, delegate];
        if delegate.is_null() {
            crate::log::line("default browser: no app delegate for links");
            return;
        }
        let cls = objc2::ffi::object_getClass(delegate) as *mut AnyClass;
        let imp: Imp = std::mem::transmute(open_urls as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject));
        objc2::ffi::class_addMethod(cls, sel!(application:openURLs:), imp, c"v@:@@".as_ptr());
    }
}

/// Windows only: the registration shows the chosen app icon.
pub fn set_icon(_index: usize) {}
