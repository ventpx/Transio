//! Discover the current desktop on demand. No bundled image or guessed file
//! path is a substitute for the background the user actually sees.
use super::*;

#[cfg(target_os = "macos")]
pub fn load(display: Option<u32>) -> Option<RgbaImage> {
    desktop_layer(display).or_else(active_aerial)
}

// Aerials may expose only a solid WindowManager placeholder. Resolve the
// system poster for the active asset, never the unrelated default HEIC.
// A single global choice is unambiguous only without Space/display overrides.
#[cfg(target_os = "macos")]
fn active_aerial() -> Option<RgbaImage> {
    let root = std::env::home_dir()?.join("Library/Application Support/com.apple.wallpaper");
    let store = plist::Value::from_file(root.join("Store/Index.plist")).ok()?;
    let id = aerial_id(&store)?;
    let movie = root.join("aerials/videos").join(format!("{id}.mov"));
    if !movie.is_file() {
        return None;
    }
    aerial_frame(&movie)
}

#[cfg(target_os = "macos")]
fn aerial_frame(path: &std::path::Path) -> Option<RgbaImage> {
    use foreign_types::ForeignType;
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_core_media::{CMTime, kCMTimeZero};
    use objc2_foundation::{NSString, NSURL};
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
        // AVFoundation's generator returns a +1 CGImage. Take it into
        // CGImage's RAII wrapper before the autoreleased asset is released.
        unsafe {
            let asset: *mut AnyObject = msg_send![class!(AVURLAsset),URLAssetWithURL:&*url,options:std::ptr::null::<AnyObject>()];
            if asset.is_null() {
                return None;
            }
            let generator: *mut AnyObject =
                msg_send![class!(AVAssetImageGenerator),assetImageGeneratorWithAsset:asset];
            if generator.is_null() {
                return None;
            }
            let image: *mut objc2_core_graphics::CGImage = msg_send![generator,copyCGImageAtTime:kCMTimeZero,actualTime:std::ptr::null_mut::<CMTime>(),error:std::ptr::null_mut::<*mut AnyObject>()];
            if image.is_null() {
                return None;
            }
            bitmap(core_graphics::image::CGImage::from_ptr(image.cast()))
        }
    })
}

#[cfg(target_os = "macos")]
fn aerial_id(store: &plist::Value) -> Option<String> {
    let index = store.as_dictionary()?;
    for key in ["Spaces", "Displays"] {
        if !index.get(key)?.as_dictionary()?.is_empty() {
            return None;
        }
    }
    let all = index.get("AllSpacesAndDisplays")?.as_dictionary()?;
    let choices = all
        .get("Desktop")
        .or_else(|| all.get("Linked"))?
        .as_dictionary()?
        .get("Content")?
        .as_dictionary()?
        .get("Choices")?
        .as_array()?;
    let [choice] = choices.as_slice() else {
        return None;
    };
    let choice = choice.as_dictionary()?;
    if choice.get("Provider")?.as_string()? != "com.apple.wallpaper.choice.aerials" {
        return None;
    }
    let config = plist::Value::from_reader(std::io::Cursor::new(
        choice.get("Configuration")?.as_data()?,
    ))
    .ok()?;
    let id = config.as_dictionary()?.get("assetID")?.as_string()?;
    (id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .then(|| id.to_owned())
}

#[cfg(target_os = "macos")]
fn desktop_layer(display: Option<u32>) -> Option<RgbaImage> {
    use core_foundation::{dictionary::CFDictionary, number::CFNumber, string::CFString};
    use core_graphics::{
        access::ScreenCaptureAccess, display::CGDisplay, geometry::CGRect, window::*,
    };
    if !ScreenCaptureAccess.preflight() {
        return None;
    }
    let screen = display.map(CGDisplay::new).unwrap_or_else(CGDisplay::main);
    let bounds = screen.bounds();
    unsafe extern "C" {
        fn CGWindowLevelForKey(key: i32) -> i32;
    }
    // kCGDesktopWindowLevelKey in CGWindowLevel.h. WindowManager can
    // composite a dynamic wallpaper one level below the desktop.
    let desktop = unsafe { CGWindowLevelForKey(2) };
    let windows =
        create_description_from_array(create_window_list(kCGWindowListOptionOnScreenOnly, 0)?)?;
    for window in windows.iter() {
        let number = |key: &str| {
            window
                .find(CFString::new(key))?
                .downcast::<CFNumber>()?
                .to_i32()
        };
        let Some(layer) = number("kCGWindowLayer") else {
            continue;
        };
        if !(desktop - 1..=desktop).contains(&layer) {
            continue;
        }
        let Some(owner) = window
            .find(CFString::new("kCGWindowOwnerName"))
            .and_then(|v| v.downcast::<CFString>())
        else {
            continue;
        };
        if !matches!(
            owner.to_string().as_str(),
            "WallpaperAgent" | "Wallpaper" | "Dock" | "WindowManager"
        ) {
            continue;
        }
        let rect = window
            .find(CFString::new("kCGWindowBounds"))
            .and_then(|v| v.downcast::<CFDictionary>())
            .and_then(|d| CGRect::from_dict_representation(&d));
        if !rect.is_some_and(|r| {
            r.origin.x == bounds.origin.x
                && r.origin.y == bounds.origin.y
                && r.size.width == bounds.size.width
                && r.size.height == bounds.size.height
        }) {
            continue;
        }
        let id = u32::try_from(number("kCGWindowNumber")?).ok()?;
        // Include only the desktop surface. Never include Finder icons,
        // application windows, notifications or a screenshot of the display.
        let image = create_image(
            bounds,
            kCGWindowListOptionIncludingWindow,
            id,
            kCGWindowImageBoundsIgnoreFraming,
        )?;
        return bitmap(image);
    }
    None
}

#[cfg(target_os = "macos")]
fn bitmap(image: core_graphics::image::CGImage) -> Option<RgbaImage> {
    use core_graphics::{
        base::kCGImageAlphaPremultipliedLast,
        color_space::CGColorSpace,
        context::CGContext,
        geometry::{CGPoint, CGRect, CGSize},
    };
    let scale = (2560. / image.width().max(image.height()) as f64).min(1.);
    let (w, h) = (
        (image.width() as f64 * scale).round() as usize,
        (image.height() as f64 * scale).round() as usize,
    );
    if w < 2 || h < 2 {
        return None;
    }
    let mut ctx = CGContext::create_bitmap_context(
        None,
        w,
        h,
        8,
        w * 4,
        &CGColorSpace::create_device_rgb(),
        kCGImageAlphaPremultipliedLast,
    );
    ctx.draw_image(
        CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w as f64, h as f64)),
        &image,
    );
    let bytes = ctx.data();
    if !bytes
        .as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[3] == 255 && px != &bytes[..4])
    {
        return None;
    }
    RgbaImage::from_raw(w as u32, h as u32, bytes.to_vec())
}

#[cfg(target_os = "windows")]
pub fn load(_: Option<u32>) -> Option<RgbaImage> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETDESKWALLPAPER, SystemParametersInfoW,
    };
    // SPI_GETDESKWALLPAPER cannot distinguish per-monitor choices.
    if xcap::Monitor::all().ok()?.len() != 1 {
        return None;
    }
    let mut path = [0u16; 32768];
    // The OS writes at most uiParam UTF-16 code units to our buffer.
    if unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            path.as_mut_ptr().cast(),
            0,
        )
    } == 0
    {
        return None;
    }
    let end = path.iter().position(|c| *c == 0)?;
    native::decode(std::path::Path::new(
        &String::from_utf16(&path[..end]).ok()?,
    ))
    .ok()
}

#[cfg(target_os = "linux")]
pub fn load(_: Option<u32>) -> Option<RgbaImage> {
    if !std::env::var("XDG_CURRENT_DESKTOP")
        .ok()?
        .split(':')
        .any(|s| s.eq_ignore_ascii_case("gnome"))
    {
        return None;
    }
    fn property(schema: &str, key: &str) -> Option<String> {
        let out = std::process::Command::new("gsettings")
            .args(["get", schema, key])
            .output()
            .ok()?;
        out.status.success().then(|| {
            String::from_utf8_lossy(&out.stdout)
                .trim()
                .trim_matches('\'')
                .to_owned()
        })
    }
    let key = if property("org.gnome.desktop.interface", "color-scheme").as_deref()
        == Some("prefer-dark")
    {
        "picture-uri-dark"
    } else {
        "picture-uri"
    };
    let uri = property("org.gnome.desktop.background", key)?;
    native::decode(&reqwest::Url::parse(&uri).ok()?.to_file_path().ok()?).ok()
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires an active desktop and Screen Recording permission"]
fn live_desktop_layer() {
    let image = load(None).expect("No active wallpaper layer");
    eprintln!("desktop surface {} × {}", image.width(), image.height());
    assert!(image.pixels().any(|p| p != &image[(0, 0)]));
}
