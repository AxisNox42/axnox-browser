//! Putting text and pictures on the system clipboard (the page menu's copy rows that the web
//! engine does not do itself: addresses, a capture of the page).
#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

    /// Memory the clipboard takes over.
    fn global(bytes: &[u8]) -> Option<HGLOBAL> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            let _ = GlobalUnlock(h);
            Some(h)
        }
    }

    /// Replaces the clipboard with `formats` (format id, bytes). The clipboard can be held by
    /// another app for a moment: a few tries.
    fn put(formats: &[(u32, Vec<u8>)]) -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                let mut ok = unsafe { EmptyClipboard() }.is_ok();
                for (f, bytes) in formats {
                    ok &= global(bytes).is_some_and(|h| unsafe { SetClipboardData(*f, Some(HANDLE(h.0))) }.is_ok());
                }
                unsafe {
                    let _ = CloseClipboard();
                }
                return ok;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        false
    }

    pub fn copy_text(s: &str) -> bool {
        let mut b: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        b.shrink_to_fit();
        put(&[(CF_UNICODETEXT.0 as u32, b)])
    }

    /// A PNG as a picture: the PNG itself (kept by apps that know it, with transparency) and
    /// a plain bitmap for the rest.
    pub fn copy_png(png: &[u8]) -> bool {
        let Some(dib) = super::png_to_dib(png) else { return false };
        let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        put(&[(CF_DIB.0 as u32, dib), (png_format, png.to_vec())])
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn copy_text(_s: &str) -> bool {
        false
    }
    pub fn copy_png(_png: &[u8]) -> bool {
        false
    }
}

pub use imp::*;

/// A PNG as a bottom-up 32-bit BITMAPINFOHEADER + BGRA pixels (CF_DIB).
#[cfg_attr(not(windows), allow(dead_code))]
fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let src = &buf[..info.buffer_size()];
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    let mut out = Vec::with_capacity(40 + w * h * 4);
    for v in [40u32, w as u32, h as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits
    out.extend_from_slice(&[0u8; 24]); // BI_RGB, size, resolution, colors
    for y in (0..h).rev() {
        for x in 0..w {
            let p = &src[(y * w + x) * ch..][..ch];
            let (r, g, b, a) = match ch {
                4 => (p[0], p[1], p[2], p[3]),
                3 => (p[0], p[1], p[2], 255),
                2 => (p[0], p[0], p[0], p[1]),
                _ => (p[0], p[0], p[0], 255),
            };
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    Some(out)
}
