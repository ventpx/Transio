//! Freeze the virtual desktop once, then repaint only the changing selection.
use std::{cell::Cell, mem::size_of, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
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
    let desktop = Desktop::snapshot(left, top, width, height)?;
    let hwnd = selection_overlay(left, top, width, height)?;
    // SAFETY: the window and the borrowed desktop live on this thread. Clear
    // the pointer before destruction, including on cancellation.
    let rect = unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&raw const desktop) as isize);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
        let result = desktop.select(hwnd);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        result?
    };
    let image = desktop.crop(rect);
    drop(desktop);
    image.save(path).map_err(|e| e.to_string())
}

struct Desktop {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *const u32,
    black: HDC,
    black_pixel: HBITMAP,
    width: i32,
    height: i32,
    selection: Cell<RECT>,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: deleting the memory DC deselects the bitmap before deletion.
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            DeleteDC(self.black);
            DeleteObject(self.black_pixel);
        }
    }
}

impl Desktop {
    fn snapshot(x: i32, y: i32, w: i32, h: i32) -> Result<Self, String> {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        // SAFETY: this top-down DIB is both the frozen source for painting and
        // the original pixels for export. No other thread accesses its DC.
        unsafe {
            let screen = GetDC(ptr::null_mut());
            if screen.is_null() {
                return Err("Cannot open the desktop device context.".into());
            }
            let mut bits = ptr::null_mut();
            let dc = CreateCompatibleDC(screen);
            let bitmap =
                CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            // GdiAlphaBlend needs a real color bitmap, not the default
            // monochrome placeholder in a new memory DC.
            let black = CreateCompatibleDC(screen);
            let black_pixel = CreateCompatibleBitmap(screen, 1, 1);
            let desktop = Self {
                black,
                black_pixel,
                dc,
                bitmap,
                pixels: bits.cast(),
                width: w,
                height: h,
                selection: Cell::default(),
            };
            let ok = !black.is_null()
                && !black_pixel.is_null()
                && !SelectObject(black, black_pixel).is_null()
                && PatBlt(black, 0, 0, 1, 1, BLACKNESS) != 0
                && !dc.is_null()
                && !bitmap.is_null()
                && !bits.is_null()
                && !SelectObject(dc, bitmap).is_null()
                && BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            ReleaseDC(ptr::null_mut(), screen);
            if !ok {
                return Err("Could not capture the virtual desktop.".into());
            }
            Ok(desktop)
        }
    }

    unsafe fn paint(&self, dc: HDC, b: RECT) {
        let (x, y, w, h) = (b.left, b.top, b.right - b.left, b.bottom - b.top);
        let r = self.selection.get();
        // SAFETY: caller provides a valid paint DC clipped to the dirty region.
        unsafe {
            BitBlt(dc, x, y, w, h, self.dc, x, y, SRCCOPY);
            ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
            GdiAlphaBlend(
                dc,
                x,
                y,
                w,
                h,
                self.black,
                0,
                0,
                1,
                1,
                BLENDFUNCTION {
                    SourceConstantAlpha: 128,
                    ..Default::default()
                },
            );
        }
    }

    fn crop(&self, r: RECT) -> image::RgbImage {
        // SAFETY: selection coordinates are clamped to the DIB. Finish all
        // pending GDI accesses before reading the packed, 32-bit scanlines.
        unsafe {
            GdiFlush();
            let pixels =
                std::slice::from_raw_parts(self.pixels, self.width as usize * self.height as usize);
            image::RgbImage::from_fn(
                (r.right - r.left) as u32,
                (r.bottom - r.top) as u32,
                |x, y| {
                    let i = (r.top as usize + y as usize) * self.width as usize
                        + r.left as usize
                        + x as usize;
                    let p = pixels[i];
                    image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8])
                },
            )
        }
    }

    fn select(&self, hwnd: HWND) -> Result<RECT, String> {
        let mut start = None;
        let mut msg = MSG::default();
        // SAFETY: wait for local window events; a static desktop needs no timer.
        unsafe {
            while GetMessageW(&mut msg, hwnd, 0, 0) > 0 {
                let x = (msg.lParam as i16 as i32).clamp(0, self.width - 1);
                let y = ((msg.lParam >> 16) as i16 as i32).clamp(0, self.height - 1);
                match msg.message {
                    WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam == VK_ESCAPE as usize => break,
                    WM_CLOSE | WM_CANCELMODE | WM_RBUTTONDOWN => break,
                    WM_LBUTTONDOWN => {
                        SetCapture(hwnd);
                        start = Some((x, y));
                    }
                    WM_MOUSEMOVE | WM_LBUTTONUP => {
                        let Some((sx, sy)) = start else { continue };
                        let mut rect = RECT {
                            left: x.min(sx),
                            top: y.min(sy),
                            right: x.max(sx) + 1,
                            bottom: y.max(sy) + 1,
                        };
                        if msg.message == WM_LBUTTONUP {
                            ReleaseCapture();
                            if sx != x && sy != y {
                                return Ok(rect);
                            }
                            start = None;
                            rect = RECT::default();
                        }
                        let previous = self.selection.replace(rect);
                        let changed = CreateRectRgnIndirect(&previous);
                        let next = CreateRectRgnIndirect(&rect);
                        CombineRgn(changed, changed, next, RGN_XOR);
                        InvalidateRgn(hwnd, changed, 0);
                        DeleteObject(changed);
                        DeleteObject(next);
                    }
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
        Err("Screen capture cancelled.".into())
    }
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: userdata points to the borrowed Desktop only while the caller
    // owns the window. BeginPaint clips both operations to the invalid region.
    unsafe {
        // A synchronous close (Alt+F4) must wake the waiting selection loop.
        if msg == WM_CLOSE {
            PostMessageW(hwnd, WM_CANCELMODE, 0, 0);
            return 0;
        }
        if msg == WM_PAINT {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let desktop = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Desktop;
            if let Some(source) = desktop.as_ref() {
                source.paint(dc, paint.rcPaint);
            }
            EndPaint(hwnd, &paint);
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

fn selection_overlay(left: i32, top: i32, width: i32, height: i32) -> Result<HWND, String> {
    // SAFETY: the class, cursor and window procedure remain valid for the
    // process lifetime. Create hidden with final position and styles.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(overlay_proc),
            hInstance: GetModuleHandleW(ptr::null()),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_CROSS),
            lpszClassName: windows_sys::w!("TransioCaptureOverlay"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.lpszClassName,
            ptr::null(),
            WS_POPUP,
            left,
            top,
            width,
            height,
            ptr::null_mut(),
            ptr::null_mut(),
            class.hInstance,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let disabled = 1i32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as _,
            (&raw const disabled).cast(),
            size_of::<i32>() as u32,
        );
        Ok(hwnd)
    }
}

#[test]
fn hidden_overlay_preserves_reverse_drag_pixels_and_can_cancel() {
    let desktop = Desktop::snapshot(0, 0, 8, 8).unwrap();
    let hwnd = selection_overlay(0, 0, 8, 8).unwrap();
    // SAFETY: draw a synthetic sample into our own memory DC and send messages
    // only to this thread's hidden window.
    unsafe {
        assert_ne!(SetPixelV(desktop.dc, 2, 3, 0x00332211), 0);
        for (event, pos) in [
            (WM_LBUTTONDOWN, 6 | (7 << 16)),
            (WM_MOUSEMOVE, 4 | (5 << 16)),
            (WM_LBUTTONUP, 2 | (3 << 16)),
        ] {
            assert_ne!(PostMessageW(hwnd, event, 0, pos), 0);
        }
        let rect = desktop.select(hwnd).unwrap();
        desktop.selection.set(rect);
        let output = Desktop::snapshot(0, 0, 8, 8).unwrap();
        assert_ne!(SetPixelV(desktop.dc, 1, 1, 0x705040), 0);
        desktop.paint(
            output.dc,
            RECT {
                right: 8,
                bottom: 8,
                ..Default::default()
            },
        );
        SelectClipRgn(output.dc, ptr::null_mut());
        assert_eq!(GetPixel(output.dc, 1, 1), 0x382820);
        assert_eq!(GetPixel(output.dc, 2, 3), 0x332211);
        let image = desktop.crop(rect);
        assert_eq!(image.dimensions(), (5, 5));
        assert_eq!(image[(0, 0)].0, [17, 34, 51]);
        assert_ne!(PostMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0), 0);
        assert!(desktop.select(hwnd).is_err());
        DestroyWindow(hwnd);
    }
}

#[test]
fn selection_overlay_has_no_frame_or_taskbar_entry() {
    use windows_sys::Win32::Foundation::{POINT, RECT};

    let hwnd = selection_overlay(-24, 16, 480, 320).unwrap();

    let mut origin = POINT::default();
    let mut client = RECT::default();
    // SAFETY: this test owns the hidden HWND and both output structures are writable.
    unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        assert_ne!(ClientToScreen(hwnd, &mut origin), 0);
        assert_ne!(GetClientRect(hwnd, &mut client), 0);
        assert_eq!(
            (origin.x, origin.y, client.right, client.bottom),
            (-24, 16, 480, 320)
        );
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let extended = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        assert_eq!(style & (WS_CAPTION | WS_THICKFRAME), 0);
        assert_ne!(style & WS_POPUP, 0);
        assert_ne!(extended & WS_EX_TOOLWINDOW, 0);
        assert_ne!(extended & WS_EX_TOPMOST, 0);
        DestroyWindow(hwnd);
    }
}
