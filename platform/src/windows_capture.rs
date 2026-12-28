//! Select on the live desktop. Only the final physical rectangle reaches GDI readback.
use crate::{CaptureError, capture_region::Region};
use std::{
    cell::Cell,
    mem::size_of,
    path::Path,
    ptr,
    sync::{Mutex, OnceLock},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmSetWindowAttribute},
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("Transio.RegionPicker");
const CUTOUT: u32 = 0x00ff00ff;

// A picker and all its WM_PAINT callbacks run on the same blocking worker.
// Keep window-local coordinates here, never a borrowed pointer into the caller.
thread_local! {
    static SELECTION: Cell<Option<RECT>> = const { Cell::new(None) };
}

pub(crate) fn capture(path: &Path) -> Result<(), CaptureError> {
    // The preview and translation panes can both request a capture.
    static ACTIVE: Mutex<()> = Mutex::new(());
    let active = ACTIVE.try_lock().map_err(|_| CaptureError::Cancelled)?;
    // SAFETY: change only this worker's context, restoring it before returning to the pool.
    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if previous.is_null() {
        return Err(std::io::Error::last_os_error().to_string().into());
    }
    let result = choose_region().and_then(|area| {
        // The picker is destroyed before waiting for desktop composition.
        // Never capture the tinted overlay or its outline.
        if unsafe { DwmFlush() } < 0 {
            return Err(CaptureError::Failed("Cannot refresh the desktop.".into()));
        }
        snapshot(area).map_err(CaptureError::Failed)
    });
    unsafe { SetThreadDpiAwarenessContext(previous) };
    drop(active);
    result?.save(path).map_err(|e| e.to_string().into())
}

fn choose_region() -> Result<Region, CaptureError> {
    // SAFETY: metrics and the picker belong to this DPI-aware worker thread.
    unsafe {
        let desktop = Region {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        };
        if desktop.width <= 0 || desktop.height <= 0 {
            return Err(CaptureError::Failed("No display available.".into()));
        }
        SELECTION.set(None);
        let hwnd = selection_overlay(desktop)?;
        let result = if SetLayeredWindowAttributes(hwnd, CUTOUT, 78, LWA_ALPHA | LWA_COLORKEY) != 0
        {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_CROSS));
            UpdateWindow(hwnd);
            drag(hwnd, desktop)
        } else {
            Err(std::io::Error::last_os_error().to_string().into())
        };
        ShowWindow(hwnd, SW_HIDE);
        if GetCapture() == hwnd {
            ReleaseCapture();
        }
        DestroyWindow(hwnd);
        SELECTION.set(None);
        result
    }
}

fn selection_overlay(desktop: Region) -> Result<HWND, CaptureError> {
    static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
    // SAFETY: class name and window procedure live for the process lifetime.
    // Create the window hidden with its final position and styles.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        REGISTERED
            .get_or_init(|| {
                let class = WNDCLASSW {
                    hInstance: instance,
                    lpszClassName: CLASS,
                    lpfnWndProc: Some(window_proc),
                    hCursor: LoadCursorW(ptr::null_mut(), IDC_CROSS),
                    ..Default::default()
                };
                if RegisterClassW(&class) == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                Ok(())
            })
            .clone()?;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            ptr::null(),
            WS_POPUP,
            desktop.x,
            desktop.y,
            desktop.width,
            desktop.height,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string().into());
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

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows supplies the HWND. The paint DC is valid until EndPaint,
    // and the brushes are stock objects owned by the system.
    unsafe {
        match msg {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                FillRect(dc, &paint.rcPaint, GetStockObject(BLACK_BRUSH));
                if let Some(mut rect) = SELECTION.get() {
                    SetDCBrushColor(dc, CUTOUT);
                    FillRect(dc, &rect, GetStockObject(DC_BRUSH));
                    InflateRect(&mut rect, 1, 1);
                    FrameRect(dc, &rect, GetStockObject(WHITE_BRUSH));
                }
                EndPaint(hwnd, &paint);
                0
            }
            WM_CLOSE | WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED | WM_DISPLAYCHANGE => {
                // Wake even a blocked GetMessage without posting WM_QUIT to a pooled thread.
                if IsWindowVisible(hwnd) != 0 {
                    PostMessageW(hwnd, WM_APP, 0, 0);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn drag(hwnd: HWND, desktop: Region) -> Result<Region, CaptureError> {
    let mut start = None;
    // SAFETY: the picker remains alive until this loop returns. MSG.pt is in
    // screen pixels, including negative origins on secondary displays.
    unsafe {
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, hwnd, 0, 0) {
                -1 => return Err(std::io::Error::last_os_error().to_string().into()),
                0 => return Err(CaptureError::Cancelled),
                _ => {}
            }
            let point = (msg.pt.x, msg.pt.y);
            match msg.message {
                WM_APP | WM_RBUTTONDOWN => return Err(CaptureError::Cancelled),
                WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam == VK_ESCAPE as usize => {
                    return Err(CaptureError::Cancelled);
                }
                WM_LBUTTONDOWN => {
                    // The color-keyed interior is transparent to hit testing.
                    // Keep receiving the drag even inside it or across displays.
                    SetCapture(hwnd);
                    if GetCapture() != hwnd {
                        return Err(CaptureError::Cancelled);
                    }
                    start = Some(point);
                }
                WM_MOUSEMOVE | WM_LBUTTONUP if start.is_some() => {
                    let area = start.and_then(|origin| desktop.selection(origin, point));
                    if msg.message == WM_LBUTTONUP {
                        return area.ok_or(CaptureError::Cancelled);
                    }
                    let next = area.map(|r| RECT {
                        left: r.x - desktop.x,
                        top: r.y - desktop.y,
                        right: r.x - desktop.x + r.width,
                        bottom: r.y - desktop.y + r.height,
                    });
                    let old = SELECTION.replace(next);
                    // The overlapping cutout stays transparent. Invalidate only
                    // the changed strips and the two one-pixel outlines.
                    let mut common = RECT::default();
                    if let (Some(a), Some(b)) = (old, next) {
                        IntersectRect(&mut common, &a, &b);
                    }
                    for mut rect in [old, next].into_iter().flatten() {
                        InflateRect(&mut rect, 1, 1);
                        if IsRectEmpty(&common) != 0 {
                            InvalidateRect(hwnd, &rect, 0);
                            continue;
                        }
                        for strip in [
                            RECT {
                                bottom: common.top,
                                ..rect
                            },
                            RECT {
                                top: common.bottom,
                                ..rect
                            },
                            RECT {
                                left: rect.left,
                                right: common.left,
                                ..common
                            },
                            RECT {
                                left: common.right,
                                right: rect.right,
                                ..common
                            },
                        ] {
                            InvalidateRect(hwnd, &strip, 0);
                        }
                    }
                }
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn snapshot(area: Region) -> Result<image::RgbaImage, String> {
    let Region {
        x,
        y,
        width: w,
        height: h,
    } = area;
    let mut pixels = image::RgbaImage::new(w as u32, h as u32);
    // SAFETY: every GDI object is released below. The destination bitmap is detached before
    // GetDIBits, and its 32-bit top-down rows exactly match the RGBA buffer stride.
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
            return Err("Could not capture the selected area.".into());
        }
    }
    // Convert GDI's BGRX in place, without another selection-sized allocation.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
        pixel[3] = 255;
    }
    Ok(pixels)
}

#[test]
fn selection_overlay_has_no_frame_or_taskbar_entry() {
    use windows_sys::Win32::Foundation::{POINT, RECT};

    let desktop = Region {
        x: -24,
        y: 16,
        width: 480,
        height: 320,
    };
    let hwnd = selection_overlay(desktop).unwrap();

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
        assert_ne!(extended & WS_EX_LAYERED, 0);
        assert_ne!(PostMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0), 0);
        assert!(matches!(drag(hwnd, desktop), Err(CaptureError::Cancelled)));
        DestroyWindow(hwnd);
    }
}
