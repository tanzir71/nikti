//! A passive, click-through marker. Only geometry leaves the UIA worker.
//! This window draws its own pixels and never receives workbook contents.
use super::{Area, Physical, client, surface};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, sync_channel},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::{
            CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_QUALITY, DT_CENTER,
            DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, GdiFlush, OUT_DEFAULT_PRECIS,
            SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, GA_ROOT, GetAncestor, MSG,
                PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, ShowWindow, ULW_COLORKEY,
                UpdateLayeredWindow, WM_QUIT, WS_DISABLED, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
            },
        },
    },
    core::w,
};

struct Marker(HWND);

impl Drop for Marker {
    fn drop(&mut self) {
        // SAFETY: the creating thread owns this popup and never shares it.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn colors(dark: bool) -> Option<(u32, COLORREF)> {
    let tokens: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../design/tokens.json"
    )))
    .ok()?;
    let read = |name: &str| {
        let hex = tokens["color"][name][usize::from(dark)].as_str()?;
        u32::from_str_radix(hex.strip_prefix('#')?, 16)
            .ok()
            .filter(|rgb| *rgb != 0)
    };
    let text = read("bg/surface")?;
    // DIB pixels use BGR byte order. COLORREF uses RGB byte order.
    Some((read("accent/default")?, COLORREF(text.swap_bytes() >> 8)))
}

pub(in crate::pilot::sheet::excel) fn outline(
    window: HWND,
    area: Area,
    dark: bool,
    closed: Receiver<()>,
) {
    let Ok(frame) = client(window) else { return };
    if !area.within(frame) || !matches!(closed.try_recv(), Err(TryRecvError::Empty)) {
        return;
    }
    // Do not mark an unrelated window that is covering the selected range.
    // SAFETY: point queries return handles only. Never activate the window.
    let dpi = unsafe {
        for x in [area.left, area.right - 1] {
            for y in [area.top, area.bottom - 1] {
                if GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) != window {
                    return;
                }
            }
        }
        GetDpiForWindow(window).clamp(96, 288) as i32
    };
    // A small range can finish its second pass before the first paint.
    // Bound the wait even if window creation is slow or unavailable.
    let (started, ready) = sync_channel(1);
    if std::thread::Builder::new()
        .name("pilot-range-marker".into())
        .spawn(move || {
            let _ = display(area, frame, dpi, dark, closed, started);
        })
        .is_ok()
    {
        let _ = ready.recv_timeout(Duration::from_millis(100));
    }
}

struct Layout {
    origin: POINT,
    size: SIZE,
    border: Area,
    cells: Area,
    label: RECT,
    font_height: i32,
}

// Coordinates in the popup are relative to its top left. Clip the outside
// edges at the Excel client boundary without painting over a selected value.
fn layout(area: Area, frame: Area, dpi: i32) -> Option<Layout> {
    if !area.within(frame) || !(96..=288).contains(&dpi) {
        return None;
    }
    let scale = |n: i32| (n * dpi + 48) / 96;
    let edge = scale(2);
    let tag = scale(21);
    let tag_width = scale(44);
    let width = area.right.checked_sub(area.left)?;
    let height = area.bottom.checked_sub(area.top)?;
    if width > 2400 || height > 1600 || width * height > 2_000_000 {
        return None;
    }
    let above = frame.bottom.saturating_sub(area.bottom) < tag + edge;
    let x1 = area.left.saturating_sub(edge).max(frame.left);
    let x2 = area.right.saturating_add(edge).min(frame.right);
    let y1 = area.top.saturating_sub(edge).max(frame.top);
    let y2 = area.bottom.saturating_add(edge).min(frame.bottom);
    let cx = (x2 - x1).max(tag_width);
    let cy = y2 - y1 + tag;
    let left = x1.min(frame.right.checked_sub(cx)?);
    let top = y1.checked_sub(if above { tag } else { 0 })?;
    if left < frame.left || top < frame.top || top.checked_add(cy)? > frame.bottom {
        return None;
    }
    let border = Area {
        left: x1 - left,
        right: x2 - left,
        top: y1 - top,
        bottom: y2 - top,
    };
    let cells = Area {
        left: area.left - left,
        right: area.right - left,
        top: area.top - top,
        bottom: area.bottom - top,
    };
    let label_x = (cells.left + width * 2 / 3).min(cx - tag_width);
    let label_y = if above { 0 } else { border.bottom };
    Some(Layout {
        origin: POINT { x: left, y: top },
        size: SIZE { cx, cy },
        border,
        cells,
        label: RECT {
            left: label_x,
            top: label_y,
            right: label_x + tag_width,
            bottom: label_y + tag,
        },
        font_height: scale(12),
    })
}

impl Layout {
    fn draw(&self, pixels: &mut [u32], color: u32) {
        let b = self.border;
        let c = self.cells;
        let tag = self.label;
        for (y, row) in pixels.chunks_exact_mut(self.size.cx as usize).enumerate() {
            let y = y as i32;
            if (tag.top..tag.bottom).contains(&y) {
                row[tag.left as usize..tag.right as usize].fill(color);
            } else if (c.top..c.bottom).contains(&y) {
                row[b.left as usize..c.left as usize].fill(color);
                row[c.right as usize..b.right as usize].fill(color);
            } else {
                row[b.left as usize..b.right as usize].fill(color);
            }
        }
    }
}

fn display(
    area: Area,
    frame: Area,
    dpi: i32,
    dark: bool,
    closed: Receiver<()>,
    started: SyncSender<()>,
) -> Option<()> {
    let _coordinates = Physical::enter().ok()?;
    let (color, text_color) = colors(dark)?;
    let layout = layout(area, frame, dpi)?;
    let size = layout.size;
    let origin = layout.origin;
    let (surface, bits) = surface(size.cx, size.cy).ok()?;
    // SAFETY: surface owns a zeroed 32-bit DIB of precisely these dimensions.
    // The transparent key is black. End this borrow before any GDI drawing.
    unsafe {
        let pixels =
            std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size.cx * size.cy) as usize);
        layout.draw(pixels, color);
    }
    // SAFETY: drawing stays on the private DC. Restore the old GDI object
    // before freeing the font. The system STATIC class has no input handlers.
    unsafe {
        let font = CreateFontW(
            -layout.font_height,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            0,
            w!("IBM Plex Sans"),
        );
        if font.is_invalid() {
            return None;
        }
        let old = SelectObject(surface.dc, font.into());
        if old.is_invalid() {
            let _ = DeleteObject(font.into());
            return None;
        }
        let _ = SetBkMode(surface.dc, TRANSPARENT);
        let _ = SetTextColor(surface.dc, text_color);
        let mut text: Vec<_> = "Pilot".encode_utf16().collect();
        let mut rect = layout.label;
        let painted = DrawTextW(
            surface.dc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER,
        );
        let _ = SelectObject(surface.dc, old);
        let _ = DeleteObject(font.into());
        if painted == 0 || !GdiFlush().as_bool() {
            return None;
        }
        let marker = Marker(
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("Pilot"),
                WS_POPUP | WS_DISABLED,
                origin.x,
                origin.y,
                size.cx,
                size.cy,
                None,
                None,
                None,
                None,
            )
            .ok()?,
        );
        UpdateLayeredWindow(
            marker.0,
            None,
            Some(&origin),
            Some(&size),
            Some(surface.dc),
            Some(&POINT::default()),
            COLORREF(0),
            None,
            ULW_COLORKEY,
        )
        .ok()?;
        if !matches!(closed.try_recv(), Err(TryRecvError::Empty)) {
            return None;
        }
        let _ = ShowWindow(marker.0, SW_SHOWNOACTIVATE);
        let _ = started.send(());
        let mut message = MSG::default();
        while matches!(
            closed.recv_timeout(Duration::from_millis(8)),
            Err(RecvTimeoutError::Timeout)
        ) {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return None;
                }
                DispatchMessageW(&message);
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_range_at_a_monitor_edge_keeps_the_label_inside_excel() {
        let frame = Area {
            left: -1200,
            top: -20,
            right: -50,
            bottom: 600,
        };
        let area = Area {
            left: -73,
            top: 560,
            right: -50,
            bottom: 600,
        };
        let l = layout(area, frame, 144).unwrap();
        assert_eq!(l.origin.x + l.size.cx, frame.right);
        assert_eq!(l.origin.y + l.size.cy, frame.bottom);
        assert_eq!(l.label.bottom, l.border.top);
        assert_eq!(l.label.left, 0);
        assert_eq!(l.cells.right, l.size.cx);
        assert_eq!(l.cells.bottom, l.size.cy);
    }

    #[test]
    fn the_marker_paints_no_cell_pixels() {
        let frame = Area {
            left: 0,
            top: 0,
            right: 300,
            bottom: 100,
        };
        let area = Area {
            left: 0,
            top: 0,
            right: 81,
            bottom: 30,
        };
        let l = layout(area, frame, 96).unwrap();
        assert_eq!(l.label.top, l.border.bottom);
        let mut pixels = vec![0; (l.size.cx * l.size.cy) as usize];
        l.draw(&mut pixels, 1);
        for y in 0..30 {
            let start = (l.size.cx * y) as usize;
            assert_eq!(&pixels[start..start + 81], &[0; 81]);
            assert_eq!(pixels[start + 81], 1);
        }
        assert_eq!(pixels[(30 * l.size.cx) as usize], 1);
        assert!(layout(area, area, 96).is_none());
        assert!(layout(Area { left: -1, ..area }, frame, 96).is_none());
    }
}
