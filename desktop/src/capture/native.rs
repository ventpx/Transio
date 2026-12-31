use super::*;
use std::io::Cursor;

#[derive(Debug, Clone)]
pub struct Screen {
    pub monitor: u32,
    pub bounds: Rectangle,
    pub windows: Vec<Rectangle>,
    pub pixels: Arc<RgbaImage>,
}
impl Screen {
    pub fn crop(&self, r: Rectangle) -> Region {
        let sx = self.pixels.width() as f32 / self.bounds.width;
        let sy = self.pixels.height() as f32 / self.bounds.height;
        let x = (r.x * sx).floor().max(0.) as u32;
        let y = (r.y * sy).floor().max(0.) as u32;
        let right = (((r.x + r.width) * sx).ceil() as u32).min(self.pixels.width());
        let bottom = (((r.y + r.height) * sy).ceil() as u32).min(self.pixels.height());
        Region {
            monitor: self.monitor,
            bounds: self.bounds,
            rect: r,
            x,
            y,
            w: right.saturating_sub(x),
            h: bottom.saturating_sub(y),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub monitor: u32,
    pub bounds: Rectangle,
    pub rect: Rectangle,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
impl Region {
    pub fn selection(&self, img: &Arc<RgbaImage>) -> Result<Arc<RgbaImage>, String> {
        if self.x == 0 && self.y == 0 && (self.w, self.h) == img.dimensions() {
            return Ok(Arc::clone(img));
        }
        self.cut(img).map(Arc::new)
    }

    pub fn cut(&self, img: &RgbaImage) -> Result<RgbaImage, String> {
        if self.w == 0
            || self.h == 0
            || self.x + self.w > img.width()
            || self.y + self.h > img.height()
        {
            return Err("Display changed / 屏幕已变化".into());
        }
        // copy_from can copy contiguous RGBA rows instead of visiting every pixel.
        use image::{GenericImage, GenericImageView};
        let mut out = img.buffer_with_dimensions(self.w, self.h);
        out.copy_from(&*img.view(self.x, self.y, self.w, self.h), 0, 0)
            .map_err(err)?;
        Ok(out)
    }
    #[cfg(target_os = "linux")]
    pub fn sample(&self) -> Result<RgbaImage, String> {
        self.cut(&linux::pixels(self.monitor, self.bounds)?)
    }
    #[cfg(not(target_os = "linux"))]
    pub fn sample(&self) -> Result<RgbaImage, String> {
        let monitor = xcap::Monitor::all()
            .map_err(err)?
            .into_iter()
            .find(|m| m.id().ok() == Some(self.monitor))
            .ok_or("Display disconnected")?;
        self.cut(&capture(&monitor)?)
    }
    pub fn desktop_rect(self) -> Rectangle {
        self.rect + iced::Vector::new(self.bounds.x, self.bounds.y)
    }
}

#[cfg(target_os = "linux")]
pub use super::linux::screens;
#[cfg(not(target_os = "linux"))]
pub fn screens() -> Result<Vec<Screen>, String> {
    #[cfg(target_os = "macos")]
    {
        let permission = core_graphics::access::ScreenCaptureAccess;
        if !permission.preflight() && !permission.request() {
            return Err("Allow Screen Recording in System Settings, then restart Transio. / 请在系统设置中允许屏幕录制并重启 Transio。".into());
        }
    }
    let windows: Vec<_> = xcap::Window::all()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|w| {
            if w.is_minimized().unwrap_or(false) {
                return None;
            }
            let r = Rectangle {
                x: w.x().ok()? as f32,
                y: w.y().ok()? as f32,
                width: w.width().ok()? as f32,
                height: w.height().ok()? as f32,
            };
            (r.width >= 32. && r.height >= 24.).then_some(r)
        })
        .collect();
    let mut result = vec![];
    for m in xcap::Monitor::all().map_err(err)? {
        let scale = if cfg!(target_os = "macos") {
            1.
        } else {
            m.scale_factor().unwrap_or(1.).max(0.5)
        };
        let pixels = Arc::new(capture(&m)?);
        // Windows captures physical pixels. Reading these dimensions from
        // xcap again would query the display mode twice per monitor.
        #[cfg(windows)]
        let (width, height) = pixels.dimensions();
        #[cfg(not(windows))]
        let (width, height) = (m.width().map_err(err)?, m.height().map_err(err)?);
        let raw = Rectangle {
            x: m.x().map_err(err)? as f32,
            y: m.y().map_err(err)? as f32,
            width: width as f32,
            height: height as f32,
        };
        let windows = windows
            .iter()
            .filter_map(|r| r.intersection(&raw))
            .map(|r| Rectangle {
                x: (r.x - raw.x) / scale,
                y: (r.y - raw.y) / scale,
                width: r.width / scale,
                height: r.height / scale,
            })
            .collect();
        let bounds = Rectangle {
            x: raw.x / scale,
            y: raw.y / scale,
            width: raw.width / scale,
            height: raw.height / scale,
        };
        result.push(Screen {
            bounds,
            pixels,
            windows,
            monitor: m.id().map_err(err)?,
        });
    }
    if result.is_empty() {
        return Err("No displays / 未找到显示器".into());
    }
    Ok(result)
}

pub fn open(path: PathBuf) -> Result<Source, String> {
    let image = decode(&path)?;
    Ok(Source::File(path, Arc::new(image)))
}

#[cfg(target_os = "macos")]
fn system_image(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "heic" | "heif" | "avif"))
}
pub fn decode(path: &std::path::Path) -> Result<RgbaImage, String> {
    #[cfg(target_os = "macos")]
    let converted;
    #[cfg(target_os = "macos")]
    let path = if system_image(path) {
        // Use the system HEIF codec for Finder images and dynamic wallpapers.
        converted = tempfile::Builder::new()
            .suffix(".png")
            .tempfile()
            .map_err(err)?;
        let result = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(path)
            .arg("--out")
            .arg(converted.path())
            .output()
            .map_err(err)?;
        if !result.status.success() {
            return Err("Image conversion failed / 图片转换失败".into());
        }
        converted.path()
    } else {
        path
    };
    let mut reader = image::ImageReader::open(path)
        .map_err(err)?
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(err)?;
    if img.width() as u64 * img.height() as u64 > 64 * 1024 * 1024
        || img.width().min(img.height()) == 0
    {
        return Err("Invalid image size / 图片尺寸超限".into());
    }
    Ok(img.into_rgba8())
}

#[cfg(target_os = "macos")]
pub fn finder() -> Option<PathBuf> {
    let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
    if app.bundleIdentifier()?.to_string() != "com.apple.finder" {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"tell application "Finder"
set picked to selection
if (count of picked) is 1 then return POSIX path of (item 1 of picked as alias)
end tell"#,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim_end_matches('\n'));
    (path.is_file() && (image::ImageFormat::from_path(&path).is_ok() || system_image(&path)))
        .then_some(path)
}

// Stream IDAT chunks into the final buffer, avoiding another full compressed
// frame in memory. Incompressible pixels can be smaller with stored blocks.
fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut bytes = Vec::new();
    for compression in [png::Compression::Fast, png::Compression::NoCompression] {
        bytes.clear();
        let mut encoder = png::Encoder::new(&mut bytes, img.width(), img.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(compression);
        if matches!(compression, png::Compression::Fast) {
            // Paeth avoids testing every filter on each row of the screenshot.
            encoder.set_filter(png::Filter::Paeth);
        }
        let mut writer = encoder.write_header().map_err(err)?;
        let mut stream = writer.stream_writer_with_size(65536).map_err(err)?;
        stream.write_all(img.as_raw()).map_err(err)?;
        stream.finish().map_err(err)?;
        writer.finish().map_err(err)?;
        if bytes.len() <= img.as_raw().len() + img.height() as usize + 1024 {
            break;
        }
    }
    Ok(bytes)
}

pub fn encode(img: &RgbaImage, format: image::ImageFormat) -> Result<Vec<u8>, String> {
    if format == image::ImageFormat::Png {
        return encode_png(img);
    }
    let mut bytes = Cursor::new(Vec::new());
    img.write_to(&mut bytes, format).map_err(err)?;
    Ok(bytes.into_inner())
}

#[cfg(target_os = "macos")]
pub fn copy_image(img: &RgbaImage, png: &[u8]) -> Result<(), String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeTIFF};
    use objc2_foundation::NSData;
    let tiff = encode(img, image::ImageFormat::Tiff)?;
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // Both constants are immutable AppKit pasteboard identifiers.
    if unsafe {
        board.setData_forType(Some(&NSData::with_bytes(png)), NSPasteboardTypePNG)
            && board.setData_forType(Some(&NSData::with_bytes(&tiff)), NSPasteboardTypeTIFF)
    } {
        Ok(())
    } else {
        Err("Clipboard unavailable / 无法写入剪贴板".into())
    }
}
#[cfg(not(target_os = "macos"))]
pub fn copy_image(img: &RgbaImage, _png: &[u8]) -> Result<(), String> {
    clipboard(|c| {
        c.set_image(arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: std::borrow::Cow::Borrowed(img.as_raw()),
        })
    })
}

#[cfg(target_os = "macos")]
pub fn sample_color() -> Task<Action> {
    use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
    let (tx, rx) = async_channel::bounded(1);
    let callback = block2::RcBlock::new(move |color: *mut NSColor| {
        // AppKit owns the optional color during this main-thread callback.
        let value = unsafe { color.as_ref() }
            .and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()))
            .map(|c| {
                let [r, g, b] = [c.redComponent(), c.greenComponent(), c.blueComponent()]
                    .map(|v| (v * 255.).round() as u8);
                format!("#{r:02X}{g:02X}{b:02X}")
            });
        let _ = tx.try_send(value);
    });
    // The sampler retains itself and the copied block until selection or cancellation.
    unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&callback) };
    Task::perform(async move { rx.recv().await.ok().flatten() }, |v| {
        Action::Sampled(v)
    })
}

#[cfg(target_os = "macos")]
pub(super) fn show_pin(id: Id, rendered: Arc<Rendered>, anchor: Option<Rectangle>) -> Task<()> {
    use iced::window::raw_window_handle::RawWindowHandle;
    use objc2_app_kit::{NSBitmapImageRep, NSColor, NSView};
    use objc2_foundation::{NSData, NSSize};
    use objc2_quartz_core::{CAAutoresizingMask as Resize, CALayer, kCAGravityResizeAspect};

    window::run(id, move |handle| {
        let Ok(handle) = handle.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
            return;
        };
        // SAFETY: iced owns the live NSView for this AppKit callback.
        let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
        let Some(win) = view.window() else { return };
        win.setOpaque(false);
        win.setBackgroundColor(Some(&NSColor::clearColor()));
        win.setHasShadow(false);
        let (w, h) = rendered.img.dimensions();
        win.setContentAspectRatio(NSSize::new(w.into(), h.into()));
        view.setWantsLayer(true);
        // softbuffer presents opaque RGB. On this dedicated pin view, replace
        // its visual surface with the original alpha-bearing PNG, leaving
        // hit testing and window lifetime with iced.
        if let Some(root) = view.layer()
            && let Some(rep) =
                NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&rendered.png))
            && let Some(image) = rep.CGImage()
        {
            let content = CALayer::layer();
            content.setFrame(root.bounds());
            content.setAutoresizingMask(Resize::LayerWidthSizable | Resize::LayerHeightSizable);
            // SAFETY: the sublayers are read on the main thread before we
            // attach our own. Core Animation retains the CGImage contents.
            unsafe {
                content.setContentsGravity(kCAGravityResizeAspect);
                content.setContents(Some(image.as_ref()));
                if let Some(surfaces) = root.sublayers() {
                    for surface in surfaces.iter() {
                        surface.setHidden(true);
                    }
                }
            }
            root.addSublayer(&content);
        }
        if let Some(area) = anchor {
            floating_ui::position(&win, area);
        }
        win.orderFrontRegardless();
    })
}

#[cfg(target_os = "macos")]
pub fn place(id: Id, screen: &Screen) -> Task<Action> {
    let b = screen.bounds;
    window::run(id, move |handle| {
        use iced::window::raw_window_handle::RawWindowHandle;
        use objc2_app_kit::{NSScreen, NSView};
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let RawWindowHandle::AppKit(raw) = handle.window_handle().ok()?.as_raw() else {
            return None;
        };
        // iced keeps the content view alive on the AppKit thread.
        let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
        let win = view.window()?;
        let height = NSScreen::screens(objc2::MainThreadMarker::new()?)
            .firstObject()?
            .frame()
            .size
            .height;
        use objc2_app_kit::NSWindowCollectionBehavior as Behavior;
        win.setCollectionBehavior(Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary);
        win.setLevel(25);
        win.makeKeyAndOrderFront(None);
        win.setFrame_display(
            NSRect::new(
                NSPoint::new(b.x as f64, height - (b.y + b.height) as f64),
                NSSize::new(b.width as f64, b.height as f64),
            ),
            true,
        );
        Some(())
    })
    .discard()
}
#[cfg(target_os = "linux")]
pub fn place(id: Id, screen: &Screen) -> Task<Action> {
    window::move_to(id, screen.bounds.position())
}

#[cfg(target_os = "windows")]
pub fn place(id: Id, screen: &Screen) -> Task<Action> {
    let b = screen.bounds;
    let (w, h) = screen.pixels.dimensions();
    let scale = w as f32 / b.width;
    window::run(id, move |window| {
        use iced::window::raw_window_handle::RawWindowHandle;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SWP_SHOWWINDOW, SetWindowPos,
        };
        let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        // Position in physical pixels. The window may initially be on a
        // different monitor with a different logical scale.
        unsafe {
            use windows_sys::Win32::Graphics::Dwm::{
                DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
            };
            let hwnd = raw.hwnd.get() as _;
            let disabled = 1i32;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as _,
                (&raw const disabled).cast(),
                size_of::<i32>() as u32,
            );
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                (b.x * scale).round() as i32,
                (b.y * scale).round() as i32,
                w as i32,
                h as i32,
                SWP_SHOWWINDOW,
            )
        };
        Some(())
    })
    .discard()
}

#[cfg(windows)]
pub(super) fn release_idle_heap() -> Task<Action> {
    use windows_sys::Win32::System::{
        Memory::{HeapOptimizeResources, HeapSetInformation},
        SystemServices::{
            HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
        },
    };

    Task::future(async {
        // Let the compositor finish closing and skip cleanup between rapid shots.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let _ = tokio::task::spawn_blocking(|| {
            let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
                Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
                Flags: 0,
            };
            // SAFETY: a null heap requests reclamation of free blocks across
            // process heaps. The versioned input is valid throughout the call.
            unsafe {
                HeapSetInformation(
                    std::ptr::null_mut(),
                    HeapOptimizeResources,
                    std::ptr::from_ref(&info).cast(),
                    std::mem::size_of_val(&info),
                );
            }
        })
        .await;
    })
    .discard()
}

#[cfg(target_os = "windows")]
fn capture(monitor: &xcap::Monitor) -> Result<RgbaImage, String> {
    monitor.capture_image().map_err(err)
}
#[cfg(target_os = "macos")]
fn capture(monitor: &xcap::Monitor) -> Result<RgbaImage, String> {
    if let Ok(image) = monitor.capture_image()
        && image.width() > 0
        && image.height() > 0
    {
        return Ok(image);
    }
    // System fallback on macOS versions where the legacy CG snapshot is unavailable.
    let id = monitor.id().map_err(err)?;
    let index = xcap::Monitor::all()
        .map_err(err)?
        .iter()
        .position(|m| m.id().ok() == Some(id))
        .ok_or("Display disconnected")?
        + 1;
    let dir = tempfile::tempdir().map_err(err)?;
    let file = dir.path().join("frame.png");
    let status = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-D", &index.to_string()])
        .arg(&file)
        .status()
        .map_err(err)?;
    if !status.success() {
        return Err("Screen capture failed / 屏幕采集失败".into());
    }
    decode(&file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires Screen Recording permission and a live macOS desktop"]
    fn live_monitor_geometry_and_recapture() {
        assert!(core_graphics::access::ScreenCaptureAccess.preflight());
        // Never persist a live screen or include pixels in diagnostics.
        for screen in screens().unwrap() {
            let b = screen.bounds;
            let (w, h) = screen.pixels.dimensions();
            eprintln!(
                "display {} × {} pt → {w} × {h} px, {} windows",
                b.width,
                b.height,
                screen.windows.len()
            );
            assert!(w >= b.width as u32 && h >= b.height as u32);
            let region = screen.crop(Rectangle {
                x: 10.,
                y: 10.,
                width: 100.,
                height: 60.,
            });
            let recaptured = region.sample().unwrap();
            assert_eq!(recaptured.dimensions(), (region.w, region.h));
        }
    }

    #[test]
    fn retina_negative_origin_and_reversed_drag() {
        let screen = Screen {
            monitor: 7,
            bounds: Rectangle {
                x: -500.,
                y: -100.,
                width: 500.,
                height: 400.,
            },
            windows: vec![],
            pixels: Arc::new(RgbaImage::new(1000, 800)),
        };
        let chosen = screen.crop(document::rect(Point::new(100., 150.), Point::new(3.5, 7.5)));
        assert_eq!((chosen.x, chosen.y, chosen.w, chosen.h), (7, 15, 193, 285));
        assert_eq!(chosen.cut(&screen.pixels).unwrap().dimensions(), (193, 285));
        let panel = floating_ui::Layout::new(chosen).unwrap().preview;
        let (p, size) = (panel.position(), panel.size());
        assert!(p.x < 0. && p.x + size.width <= 0. && p.x >= -400.);
    }
    #[test]
    fn streamed_png_handles_multiple_chunks_and_incompressible_rgba() {
        let mut state = 41u32;
        let raw = RgbaImage::from_fn(512, 300, |_, _| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            image::Rgba(state.to_le_bytes())
        });
        let png = encode_png(&raw).unwrap();
        assert!(png.len() < raw.as_raw().len() + 4096);
        assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), raw);
    }

    #[test]
    fn file_edits_and_encoders_preserve_source() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.png");
        let pixels = RgbaImage::from_pixel(35, 18, image::Rgba([5, 70, 210, 255]));
        pixels.save(&file).unwrap();
        let data = std::fs::read(&file).unwrap();
        let Source::File(_, loaded) = open(file.clone()).unwrap() else {
            unreachable!()
        };
        let design = document::Design {
            style: document::Beautify {
                background: Background::Twilight,
                padding: 4,
                ..Default::default()
            },
            ..Default::default()
        };
        let edited = design.render(&loaded, 1., None);
        for format in [image::ImageFormat::Png, image::ImageFormat::Tiff] {
            let bytes = encode(&edited, format).unwrap();
            assert_eq!(
                image::load_from_memory(&bytes).unwrap().into_rgba8(),
                edited
            );
        }
        assert_eq!(std::fs::read(file).unwrap(), data);
    }
}
