//! Freeze the virtual desktop, then let the user drag a rectangle on a CPU-backed GDI window.
use minifb::{CursorStyle, Key, MouseButton, MouseMode, Window, WindowOptions};
use std::{mem::size_of, path::Path, ptr};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

/// Win32 gives screen coordinates in physical pixels while this thread is per-monitor DPI aware.
pub(crate) fn capture(path: &Path) -> Result<(), String> {
    // SAFETY: only this thread's DPI context changes, and it is restored before returning.
    let old_dpi =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let result = choose_region(path);
    if !old_dpi.is_null() {
        unsafe {
            SetThreadDpiAwarenessContext(old_dpi);
        }
    }
    result
}

fn choose_region(path: &Path) -> Result<(), String> {
    // SAFETY: these system metrics take no pointers.
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if width <= 0 || height <= 0 {
        return Err("No display available.".into());
    }
    let pixels = snapshot(left, top, width, height)?;
    let (w, h) = (width as usize, height as usize);
    let options = WindowOptions {
        borderless: true,
        title: false,
        topmost: true,
        ..Default::default()
    };
    let mut window = Window::new("Easydict — select an area · Esc to cancel", w, h, options)
        .map_err(|e| e.to_string())?;
    window.set_position(left as isize, top as isize);
    window.set_cursor_style(CursorStyle::Crosshair);
    window.set_target_fps(30);
    let dimmed: Vec<u32> = pixels.iter().map(|p| (p & 0xfefefe) >> 1).collect();
    let mut frame = dimmed.clone();
    let mut start = None;
    while window.is_open() && !window.is_key_down(Key::Escape) {
        if let Some((x, y)) = window.get_mouse_pos(MouseMode::Clamp) {
            let cursor = ((x as usize).min(w - 1), (y as usize).min(h - 1));
            let down = window.get_mouse_down(MouseButton::Left);
            if down && start.is_none() {
                start = Some(cursor);
            }
            if let Some((sx, sy)) = start {
                let (x0, x1) = (sx.min(cursor.0), sx.max(cursor.0) + 1);
                let (y0, y1) = (sy.min(cursor.1), sy.max(cursor.1) + 1);
                if !down {
                    if x1 - x0 < 2 || y1 - y0 < 2 {
                        start = None;
                        continue;
                    }
                    let mut image = image::RgbImage::new((x1 - x0) as u32, (y1 - y0) as u32);
                    for (x, y, out) in image.enumerate_pixels_mut() {
                        let p = pixels[(y0 + y as usize) * w + x0 + x as usize];
                        *out = image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
                    }
                    return image.save(path).map_err(|e| e.to_string());
                }
                frame.copy_from_slice(&dimmed);
                for y in y0..y1 {
                    frame[y * w + x0..y * w + x1].copy_from_slice(&pixels[y * w + x0..y * w + x1]);
                }
            }
        }
        window
            .update_with_buffer(&frame, w, h)
            .map_err(|e| e.to_string())?;
    }
    Err("Screen capture cancelled.".into())
}

fn snapshot(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u32>, String> {
    let mut pixels = vec![
        0u32;
        (w as usize)
            .checked_mul(h as usize)
            .ok_or("Display is too large.")?
    ];
    // SAFETY: every GDI object is released below. The destination bitmap is detached before
    // GetDIBits, and its 32-bit top-down rows exactly match the preallocated u32 buffer.
    unsafe {
        let screen = GetDC(ptr::null_mut());
        if screen.is_null() {
            return Err("Cannot open the desktop device context.".into());
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let mut copied = 0;
        if !memory.is_null() && !bitmap.is_null() {
            let previous = SelectObject(memory, bitmap);
            let ok = BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
            SelectObject(memory, previous);
            if ok != 0 {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w;
                info.bmiHeader.biHeight = -h;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                copied = GetDIBits(
                    screen,
                    bitmap,
                    0,
                    h as u32,
                    pixels.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                );
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !memory.is_null() {
            DeleteDC(memory);
        }
        ReleaseDC(ptr::null_mut(), screen);
        if copied != h {
            return Err("Could not capture the virtual desktop.".into());
        }
    }
    Ok(pixels)
}
