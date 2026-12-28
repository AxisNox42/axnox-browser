//! The moving picture of a compact panel. Pages are windows of their own, so a panel that slides
//! over one used to cut a hole in the page on every frame; the hole, the page and the chrome never
//! changed in the same frame and the empty background showed between them. This is a small
//! see-through child window above the pages that carries a picture of the panel: only it moves, and
//! the system composes it. The page's hole changes once, underneath (`browser/slide.rs`).
use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, RegisterClassW, SetWindowPos, UpdateLayeredWindow, HWND_TOP, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, ULW_ALPHA, WNDCLASSW, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

pub struct Curtain(HWND);

impl Drop for Curtain {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// How much of the pixel at (x, y) a `w`×`h` box with corners of radius `r` covers (0..=1).
pub(crate) fn coverage(x: i32, y: i32, w: i32, h: i32, r: i32) -> f32 {
    let r = r as f32;
    // distance into the corner square, from the pixel's middle
    let d = |v: i32, len: i32| (r - v as f32 - 0.5).max(v as f32 + 0.5 - (len as f32 - r)).max(0.);
    let (dx, dy) = (d(x, w), d(y, h));
    if dx == 0. || dy == 0. {
        return 1.;
    }
    (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.)
}

/// `rect` (x, y, w, h) of the picture as premultiplied BGRA, corners rounded.
fn cut_out(shot: &SharedPixelBuffer<Rgba8Pixel>, [x, y, w, h]: [i32; 4], radius: i32) -> Vec<u32> {
    let (sw, sh) = (shot.width() as i32, shot.height() as i32);
    let px = shot.as_slice();
    let mut out = Vec::with_capacity((w * h) as usize);
    for j in 0..h {
        for i in 0..w {
            let (sx, sy) = (x + i, y + j);
            if sx < 0 || sy < 0 || sx >= sw || sy >= sh {
                out.push(0);
                continue;
            }
            let p = px[(sy * sw + sx) as usize];
            let a = if radius > 0 { coverage(i, j, w, h, radius) } else { 1. };
            let c = |v: u8| (v as f32 * a).round() as u32;
            out.push(c(255) << 24 | c(p.r) << 16 | c(p.g) << 8 | c(p.b));
        }
    }
    out
}

impl Curtain {
    /// The part `rect` (physical px) of the window's picture, not shown until [`Curtain::place`].
    pub fn new(parent: HWND, shot: &SharedPixelBuffer<Rgba8Pixel>, rect: [i32; 4], radius: i32) -> Option<Curtain> {
        let [_, _, w, h] = rect;
        if w <= 0 || h <= 0 {
            return None;
        }
        let bits = cut_out(shot, rect, radius);
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            let class = w!("LeptonCurtain");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: class, ..Default::default() });
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            let c = Curtain(CreateWindowExW(ex, class, w!(""), WS_CHILD, 0, 0, w, h, Some(parent), None, Some(inst.into()), None).ok()?);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top row first
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut mem = std::ptr::null_mut();
            let dib = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut mem, None, 0).ok()?;
            std::ptr::copy_nonoverlapping(bits.as_ptr(), mem as *mut u32, bits.len());
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, dib.into());
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let (size, from) = (SIZE { cx: w, cy: h }, POINT::default());
            let done = UpdateLayeredWindow(c.0, None, None, Some(&size), Some(dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(dib.into());
            done.ok()?;
            Some(c)
        }
    }

    /// Shows it above the pages with its corner at (x, y) in the main window (physical px).
    pub fn place(&self, x: i32, y: i32) {
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOP), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(h: *mut std::ffi::c_void, dc: *mut std::ffi::c_void, flags: u32) -> i32;
}

/// The window's inside as it looks now, pages included.
pub fn window_picture(h: HWND) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    const CLIENT_ONLY: u32 = 1;
    const FULL_CONTENT: u32 = 2;
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r).ok()?;
        if r.right <= 0 || r.bottom <= 0 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: r.right,
                biHeight: -r.bottom,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut mem = std::ptr::null_mut();
        let dib = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut mem, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, dib.into());
        let ok = PrintWindow(h.0, dc.0, CLIENT_ONLY | FULL_CONTENT) != 0;
        let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(r.right as u32, r.bottom as u32);
        let px = std::slice::from_raw_parts(mem as *const u32, (r.right * r.bottom) as usize);
        for (o, p) in out.make_mut_slice().iter_mut().zip(px) {
            *o = Rgba8Pixel::new((p >> 16) as u8, (p >> 8) as u8, *p as u8, 255);
        }
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(dib.into());
        ok.then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_round() {
        assert_eq!(coverage(0, 0, 100, 50, 10), 0.);
        assert_eq!(coverage(99, 49, 100, 50, 10), 0.);
        assert_eq!(coverage(10, 0, 100, 50, 10), 1.);
        assert_eq!(coverage(50, 25, 100, 50, 10), 1.);
    }

    #[test]
    fn picture_is_cut_and_premultiplied() {
        let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(4, 2);
        b.make_mut_slice().copy_from_slice(&[1u8, 2, 3, 4, 5, 6, 7, 8].map(|v| Rgba8Pixel::new(v, 0x20, 0x30, 255)));
        assert_eq!(cut_out(&b, [1, 1, 2, 1], 0), vec![0xff062030, 0xff072030]);
        // outside the window: nothing
        assert_eq!(cut_out(&b, [3, 1, 2, 1], 0), vec![0xff082030, 0]);
    }
}
