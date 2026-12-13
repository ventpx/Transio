//! Watches the current OS text selection only while the user has enabled the selection icon.
use iced::{Point, Subscription, futures::SinkExt};
use std::time::Duration;

#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub text: String,
    pub position: Option<Point>,
}

pub(crate) fn events(blocked: Vec<String>) -> Subscription<super::Message> {
    Subscription::run_with(blocked, |blocked| {
        let blocked = std::sync::Arc::new(blocked.clone());
        iced::stream::channel(2, async move |mut out| {
            let mut previous: Option<Option<String>> = None;
            let mut pointer = Pointer::new();
            loop {
                let (pressed, position) = pointer.read();
                if !pressed {
                    let skip = blocked.clone();
                    let current = tokio::task::spawn_blocking(move || {
                        transio_platform::selected_text_excluding(&skip)
                            .ok()
                            .filter(|text| text.len() <= 256 * 1024 && !text.trim().is_empty())
                    })
                    .await
                    .unwrap_or_default();
                    if previous.as_ref().is_some_and(|old| old != &current) {
                        let candidate = current.as_ref().map(|text| Candidate {
                            text: text.clone(),
                            position,
                        });
                        if out
                            .send(super::Message::SelectionChanged(candidate))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    previous = Some(current);
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        })
    })
}

#[cfg(target_os = "macos")]
struct Pointer;
#[cfg(target_os = "macos")]
impl Pointer {
    fn new() -> Self {
        Self
    }
    fn read(&mut self) -> (bool, Option<Point>) {
        use core_graphics::{
            event::CGEvent,
            event_source::{CGEventSource, CGEventSourceStateID},
        };
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
        }
        let state = CGEventSourceStateID::CombinedSessionState;
        let position = CGEventSource::new(state)
            .and_then(CGEvent::new)
            .ok()
            .map(|event| event.location())
            .map(|point| Point::new(point.x as f32, point.y as f32));
        // SAFETY: CoreGraphics accepts combined session (0) and the primary button (0).
        (unsafe { CGEventSourceButtonState(0, 0) }, position)
    }
}

#[cfg(target_os = "windows")]
struct Pointer;
#[cfg(target_os = "windows")]
impl Pointer {
    fn new() -> Self {
        Self
    }
    fn read(&mut self) -> (bool, Option<Point>) {
        use windows_sys::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
            UI::{
                HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
                Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
                WindowsAndMessaging::GetCursorPos,
            },
        };
        let mut cursor = POINT { x: 0, y: 0 };
        // SAFETY: The OS writes into initialized stack values. The returned monitor is borrowed.
        unsafe {
            let down = GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0;
            if GetCursorPos(&mut cursor) == 0 {
                return (down, None);
            }
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            let (mut dx, mut dy) = (96, 96);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
                dx = 96;
                dy = 96;
            }
            (
                down,
                Some(Point::new(
                    cursor.x as f32 * 96.0 / dx.max(1) as f32,
                    cursor.y as f32 * 96.0 / dy.max(1) as f32,
                )),
            )
        }
    }
}

#[cfg(target_os = "linux")]
struct Pointer(Option<(x11rb::rust_connection::RustConnection, u32)>);
#[cfg(target_os = "linux")]
impl Pointer {
    fn new() -> Self {
        use x11rb::connection::Connection;
        let connection = if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            x11rb::connect(None).ok().and_then(|(conn, screen)| {
                let root = conn.setup().roots.get(screen)?.root;
                Some((conn, root))
            })
        } else {
            None
        };
        Self(connection)
    }
    fn read(&mut self) -> (bool, Option<Point>) {
        use x11rb::protocol::xproto::{ConnectionExt, KeyButMask};
        let Some((conn, root)) = &self.0 else {
            return (false, None);
        };
        let Some(reply) = conn
            .query_pointer(*root)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return (false, None);
        };
        let scale = std::env::var("WINIT_X11_SCALE_FACTOR")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(1.0);
        (
            reply.mask.contains(KeyButMask::BUTTON1),
            Some(Point::new(
                f32::from(reply.root_x) / scale,
                f32::from(reply.root_y) / scale,
            )),
        )
    }
}

pub(crate) const ICON_SIZE: f32 = 28.;
pub(crate) const ICON_PADDING: f32 = 2.;
const POPUP_SIZE: f32 = ICON_SIZE + 2. * ICON_PADDING;

#[cfg(target_os = "macos")]
fn show_popup(view: &objc2_app_kit::NSView) {
    use objc2_app_kit::NSBitmapImageRep;
    use objc2_foundation::{NSData, NSPoint, NSRect, NSSize};
    use objc2_quartz_core::CALayer;

    let Some(window) = view.window() else { return };
    window.setHasShadow(false);
    // softbuffer presents an opaque RGB surface. Clip the entire view to the
    // PNG's alpha channel before showing it, including the transparent corners.
    view.setWantsLayer(true);
    if let Some(layer) = view.layer()
        && let Some(icon) =
            NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(crate::APP_ICON_BYTES))
        && let Some(image) = icon.CGImage()
    {
        let mask = CALayer::layer();
        let padding = f64::from(ICON_PADDING);
        let size = f64::from(ICON_SIZE);
        mask.setFrame(NSRect::new(
            NSPoint::new(padding, padding),
            NSSize::new(size, size),
        ));
        // SAFETY: CGImage is valid layer content. The mask is a new, unattached
        // layer and Core Animation retains it and its image.
        unsafe {
            mask.setContents(Some(image.as_ref()));
            layer.setMask(Some(&mask));
        }
    }
    window.orderFrontRegardless();
}

pub(crate) fn popup(position: Point) -> (iced::window::Id, iced::Task<super::Message>) {
    use iced::{Size, window};
    let (id, open) = window::open(window::Settings {
        size: Size::new(POPUP_SIZE, POPUP_SIZE),
        transparent: cfg!(target_os = "macos"),
        position: window::Position::Specific(position + iced::Vector::new(8., 12.)),
        decorations: false,
        visible: cfg!(target_os = "linux"),
        resizable: false,
        level: window::Level::AlwaysOnTop,
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "transio".into(),
            override_redirect: true,
        },
        ..Default::default()
    });
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let open = open.then(|id| {
        window::run(id, |window| {
            use iced::window::raw_window_handle::RawWindowHandle;
            let Ok(handle) = window.window_handle() else {
                return;
            };
            #[cfg(target_os = "macos")]
            if let RawWindowHandle::AppKit(raw) = handle.as_raw() {
                // SAFETY: iced supplies a live NSView on the AppKit thread.
                show_popup(unsafe { raw.ns_view.cast().as_ref() });
            }
            #[cfg(target_os = "windows")]
            if let RawWindowHandle::Win32(raw) = handle.as_raw() {
                use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
                // SAFETY: iced owns the HWND for the duration of the callback.
                unsafe {
                    ShowWindow(raw.hwnd.get() as _, SW_SHOWNOACTIVATE);
                }
            }
        })
    });
    let timeout = iced::Task::perform(tokio::time::sleep(Duration::from_secs(6)), move |_| {
        super::Message::DismissIcon(id)
    });
    (id, open.discard().chain(timeout))
}

pub fn cursor() -> Option<Point> {
    Pointer::new().read().1
}
