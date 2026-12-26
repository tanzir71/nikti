//! Draw only the approved Excel client rectangle into a bounded, in-memory
//! bitmap. Never read the desktop DC, clipboard, another window or a file.
mod marker;
use super::super::preview::{Area, UNAVAILABLE};
pub(super) use marker::outline;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
        SetViewportOrgEx,
    },
    Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT},
    },
};

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

// Scope physical screen coordinates to the dedicated UI Automation thread.
pub(super) struct Physical(DPI_AWARENESS_CONTEXT);
impl Physical {
    pub(super) fn enter() -> Result<Self, String> {
        // SAFETY: thread-local policy, restored by Drop on the same thread.
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if old.0.is_null() {
            return Err(UNAVAILABLE.into());
        }
        Ok(Self(old))
    }
}
impl Drop for Physical {
    fn drop(&mut self) {
        // SAFETY: previous DPI context, same thread.
        unsafe {
            let _ = SetThreadDpiAwarenessContext(self.0);
        }
    }
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}
impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: only this function owns the two GDI objects. Undo a
        // successful selection before destroying the DC and its bitmap.
        unsafe {
            if !self.previous.is_invalid() {
                let _ = SelectObject(self.dc, self.previous);
            }
            let _ = DeleteDC(self.dc);
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
        }
    }
}

fn client(window: HWND) -> Result<Area, String> {
    let mut origin = POINT::default();
    let mut rect = RECT::default();
    // SAFETY: local, initialized buffers and the original validated HWND.
    unsafe {
        GetClientRect(window, &mut rect).map_err(|_| UNAVAILABLE)?;
        if !ClientToScreen(window, &mut origin).as_bool() {
            return Err(UNAVAILABLE.into());
        }
    }
    Ok(Area {
        left: origin.x,
        top: origin.y,
        right: origin.x.checked_add(rect.right).ok_or(UNAVAILABLE)?,
        bottom: origin.y.checked_add(rect.bottom).ok_or(UNAVAILABLE)?,
    })
}

// Both the outline and optional image need an offscreen drawing surface.
// Allocation alone never copies any window pixels.
fn surface(width: i32, height: i32) -> Result<(Surface, *mut u8), String> {
    let count = width
        .checked_mul(height)
        .filter(|n| width > 0 && height > 0 && (1..=3_000_000).contains(n))
        .ok_or(UNAVAILABLE)? as usize;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    // SAFETY: this positive, bounded, top-down 32-bit DIB owns count pixels.
    // The pointer is valid only for the lifetime of the returned Surface.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err(UNAVAILABLE.into());
        }
        let mut surface = Surface {
            dc,
            bitmap: HBITMAP::default(),
            previous: HGDIOBJ::default(),
        };
        let mut bits = std::ptr::null_mut();
        surface.bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|_| UNAVAILABLE)?;
        if bits.is_null() {
            return Err(UNAVAILABLE.into());
        }
        std::ptr::write_bytes(bits.cast::<u8>(), 0, count * 4);
        surface.previous = SelectObject(dc, surface.bitmap.into());

        if surface.previous.is_invalid() {
            return Err(UNAVAILABLE.into());
        }
        Ok((surface, bits.cast::<u8>()))
    }
}

pub(super) fn capture(window: HWND, area: Area) -> Result<Vec<u8>, String> {
    let frame = client(window)?;
    if !area.within(frame) {
        return Err(UNAVAILABLE.into());
    }
    let width = area.right.checked_sub(area.left).ok_or(UNAVAILABLE)?;
    let height = area.bottom.checked_sub(area.top).ok_or(UNAVAILABLE)?;
    let left = area.left.checked_sub(frame.left).ok_or(UNAVAILABLE)?;
    let top = area.top.checked_sub(frame.top).ok_or(UNAVAILABLE)?;
    let count = width
        .checked_mul(height)
        .filter(|n| (1..=2_000_000).contains(n))
        .ok_or(UNAVAILABLE)? as usize;
    let mut rgb = Vec::with_capacity(count * 3);
    {
        // SAFETY: the DIB owns exactly count top-down 32-bit pixels, with
        // no row padding. Do not borrow the bits while GDI is drawing.
        unsafe {
            let (surface, bits) = surface(width, height)?;
            let dc = surface.dc;
            if !SetViewportOrgEx(dc, -left, -top, None).as_bool()
                || !PrintWindow(
                    window,
                    dc,
                    PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT),
                )
                .as_bool()
                || !GdiFlush().as_bool()
            {
                return Err(UNAVAILABLE.into());
            }
            for pixel in std::slice::from_raw_parts(bits.cast::<u8>(), count * 4).chunks_exact(4) {
                rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
        }
    }
    if client(window)? != frame {
        return Err(UNAVAILABLE.into());
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|_| UNAVAILABLE)?;
    writer.write_image_data(&rgb).map_err(|_| UNAVAILABLE)?;
    writer.finish().map_err(|_| UNAVAILABLE)?;
    if bytes.len() > 1024 * 1024 {
        return Err(UNAVAILABLE.into());
    }
    Ok(bytes)
}
