//! Scroll controls live outside the sampled pixels. The four thin windows
//! leave a real hole for the original application, even on RGB compositors.
use super::*;

const GAP: f32 = 10.;
const BAR: f32 = 46.;
pub const RADIUS: f32 = 12.;

#[derive(Clone, Copy)]
pub struct Layout {
    pub controls: Rectangle,
    pub preview: Rectangle,
    pub edges: [Rectangle; 4],
    anchor_y: f32,
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

impl Layout {
    pub fn new(region: Region) -> Option<Self> {
        let b = region.bounds;
        let r = region.desktop_rect();
        // Round outwards, including for fractional point selections on Retina.
        let (x, y) = (r.x.floor(), r.y.floor());
        let (right, bottom) = ((r.x + r.width).ceil(), (r.y + r.height).ceil());
        let (left, top) = (b.x + GAP, b.y + 32.);
        let (end, floor) = (b.x + b.width - GAP, b.y + b.height - GAP);
        let width = r.width.clamp(304., 420.).min(end - left);
        if width < 240. || floor - top < BAR {
            return None;
        }
        let cx = ((x + right - width) * 0.5).round().clamp(left, end - width);
        let below = bottom + GAP;
        let above = y - GAP - BAR;
        let controls = if below + BAR <= floor {
            rect(cx, below, width, BAR)
        } else if above >= top {
            rect(cx, above, width, BAR)
        } else {
            let side = if end - right - GAP >= 240. {
                right + GAP
            } else if x - left - GAP >= 240. {
                x - GAP - 240.
            } else {
                return None;
            };
            rect(side, floor - BAR, 240., BAR)
        };
        let mut candidates = [
            rect(right + GAP, top, end - right - GAP, floor - top),
            rect(left, top, x - left - GAP, floor - top),
            rect(left, below, end - left, floor - below),
            rect(left, top, end - left, y - GAP - top),
        ];
        for (index, slot) in candidates.iter_mut().enumerate() {
            if slot.intersection(&controls).is_some() {
                if controls.center_y() < slot.center_y() {
                    let dy = controls.y + BAR + GAP - slot.y;
                    slot.y += dy;
                    slot.height -= dy;
                } else {
                    slot.height = controls.y - GAP - slot.y;
                }
            }
            if slot.width < 72. || slot.height < 72. {
                continue;
            }
            let w = slot.width.min(186.);

            let px = match index {
                0 => slot.x,
                1 => slot.x + slot.width - w,
                _ => (right - w).clamp(slot.x, slot.x + slot.width - w),
            };
            let py = y.clamp(slot.y, (slot.y + slot.height - 72.).max(slot.y));
            let preview = rect(px, slot.y, w, slot.height);
            if preview.intersection(&controls).is_some() || preview.intersection(&r).is_some() {
                continue;
            }
            return Some(Self {
                controls,
                preview,
                anchor_y: py,
                edges: [
                    rect(x - 1., y - 1., right - x + 2., 1.),
                    rect(x - 1., bottom, right - x + 2., 1.),
                    rect(x - 1., y, 1., bottom - y),
                    rect(right, y, 1., bottom - y),
                ],
            });
        }
        None
    }
    pub fn thumbnail(&self, width: u32, height: u32) -> Rectangle {
        let slot = self.preview;
        let scale = (slot.width / width as f32).min(slot.height.min(520.) / height as f32);
        let w = (width as f32 * scale).round().max(1.);
        let h = (height as f32 * scale).round().max(1.);
        rect(slot.x, self.anchor_y.min(slot.y + slot.height - h), w, h)
    }
}

pub fn open(rect: Rectangle, edge: bool) -> (Id, Task<Action>) {
    let (id, open) = window::open(window::Settings {
        icon: crate::window_icon(),
        transparent: cfg!(target_os = "macos"),
        visible: !cfg!(target_os = "macos"),
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "transio".into(),
            override_redirect: true,
        },
        ..floating(rect.position(), rect.size())
    });
    let show = open
        .discard()
        .chain(shape(id, Some(rect), if edge { 0. } else { RADIUS }));
    (
        id,
        if edge {
            show.chain(window::enable_mouse_passthrough(id))
        } else {
            show
        },
    )
}

pub fn fit(id: Id, rect: Rectangle) -> Task<Action> {
    #[cfg(target_os = "macos")]
    {
        shape(id, Some(rect), RADIUS)
    }
    #[cfg(not(target_os = "macos"))]
    {
        window::move_to(id, rect.position())
            .chain(window::resize(id, rect.size()))
            .chain(shape(id, Some(rect), RADIUS))
    }
}

#[cfg(target_os = "macos")]
pub fn position(win: &objc2_app_kit::NSWindow, rect: Rectangle) {
    use objc2_app_kit::NSScreen;
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    if let Some(main) =
        objc2::MainThreadMarker::new().and_then(|mtm| NSScreen::screens(mtm).firstObject())
    {
        let top = main.frame().size.height;
        win.setFrame_display(
            NSRect::new(
                NSPoint::new(rect.x.into(), top - f64::from(rect.y + rect.height)),
                NSSize::new(rect.width.into(), rect.height.into()),
            ),
            true,
        );
    }
}

#[cfg(target_os = "macos")]
pub fn shape(id: Id, rect: Option<Rectangle>, radius: f32) -> Task<Action> {
    use iced::window::raw_window_handle::RawWindowHandle;
    use objc2_app_kit::{NSColor, NSView, NSWindowCollectionBehavior as Behavior};
    window::run(id, move |handle| {
        let Ok(handle) = handle.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
            return;
        };
        // SAFETY: iced runs this callback on the AppKit thread with a live view.
        let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
        let Some(win) = view.window() else { return };
        win.setOpaque(false);
        win.setBackgroundColor(Some(&NSColor::clearColor()));
        win.setHasShadow(false);
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setCornerRadius(radius.into());
            layer.setMasksToBounds(true);
        }
        if let Some(rect) = rect {
            win.setCollectionBehavior(Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary);
            win.setLevel(25);
            win.setIgnoresMouseEvents(radius == 0.);
            position(&win, rect);
        }
        if !win.isVisible() {
            win.orderFrontRegardless();
        }
    })
    .discard()
}

#[cfg(target_os = "windows")]
pub fn shape(id: Id, rect: Option<Rectangle>, radius: f32) -> Task<Action> {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::{
        Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE, SetWindowPos},
        },
    };
    window::run(id, move |handle| {
        let Ok(handle) = handle.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(raw) = handle.as_raw() else {
            return;
        };
        let hwnd = raw.hwnd.get() as _;
        // SAFETY: iced owns the HWND. Windows takes ownership of the region on success.
        unsafe {
            let scale = GetDpiForWindow(hwnd) as f32 / 96.;
            let px = |v: f32| (v * scale).round() as i32;
            if let Some(b) = rect {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    px(b.x),
                    px(b.y),
                    px(b.width),
                    px(b.height),
                    SWP_NOACTIVATE,
                );
            }
            if radius <= 0. {
                return;
            }
            let mut bounds = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut bounds) == 0 {
                return;
            }
            let d = px(2. * radius);
            let region = CreateRoundRectRgn(
                0,
                0,
                bounds.right - bounds.left + 1,
                bounds.bottom - bounds.top + 1,
                d,
                d,
            );
            if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    })
    .discard()
}

#[cfg(target_os = "linux")]
pub fn shape(id: Id, rect: Option<Rectangle>, radius: f32) -> Task<Action> {
    use iced::window::raw_window_handle::RawWindowHandle;
    use x11rb::protocol::{
        shape::{ConnectionExt, SK, SO},
        xproto::{ClipOrdering, ConnectionExt as _, Rectangle as Strip},
    };
    if radius <= 0. {
        return Task::none();
    }
    window::run(id, move |handle| {
        let win = match handle.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(raw) => raw.window as u32,
            RawWindowHandle::Xcb(raw) => raw.window.get(),
            _ => return None,
        };
        let (conn, _) = x11rb::connect(None).ok()?;
        let b = conn.get_geometry(win).ok()?.reply().ok()?;
        let (w, h) = rect
            .map(|r| (r.width as u16, r.height as u16))
            .unwrap_or((b.width, b.height));
        let r = (radius as u16).min(w / 2).min(h / 2);
        let mut strips = vec![Strip {
            x: 0,
            y: r as i16,
            width: w,
            height: h - 2 * r,
        }];
        for y in 0..r {
            let dy = f32::from(r - y) - 0.5;
            let dx = (f32::from(r) - (f32::from(r).powi(2) - dy * dy).sqrt()).round() as u16;
            for row in [y, h - y - 1] {
                strips.push(Strip {
                    x: dx as i16,
                    y: row as i16,
                    width: w - 2 * dx,
                    height: 1,
                });
            }
        }
        conn.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            win,
            0,
            0,
            &strips,
        )
        .ok()?
        .check()
        .ok()
    })
    .discard()
}
