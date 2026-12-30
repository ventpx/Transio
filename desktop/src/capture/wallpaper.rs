//! Discover the current desktop on demand. No bundled image or guessed file
//! path is a substitute for the background the user actually sees.
use super::*;

#[derive(Clone, Debug)]
pub enum Asset {
    Image(PathBuf),
    #[cfg(target_os = "macos")]
    Aerial(PathBuf),
}

impl Asset {
    fn image(path: PathBuf) -> Option<Self> {
        path.is_file().then_some(Self::Image(path))
    }

    pub fn load(self) -> Option<RgbaImage> {
        match self {
            Self::Image(path) => native::decode(&path).ok(),
            #[cfg(target_os = "macos")]
            Self::Aerial(movie) => {
                // Decode a private copy-on-write snapshot so the decoder never
                // opens the movie currently being played by the system.
                let dir = tempfile::tempdir().ok()?;
                let snapshot = dir.path().join("poster.mov");
                clone_asset(&movie, &snapshot)?;
                aerial_frame(&snapshot)
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub fn find() -> Option<Asset> {
    // Never capture or manipulate the live WallpaperAgent/WindowManager
    // surface. Only use an unambiguous, locally available desktop asset.
    let root = std::env::home_dir()?.join("Library/Application Support/com.apple.wallpaper");
    let store = plist::Value::from_file(root.join("Store/Index.plist")).ok()?;
    let choice = desktop_choice(&store)?;
    match choice.get("Provider")?.as_string()? {
        "com.apple.wallpaper.choice.image" => {
            let [file] = choice.get("Files")?.as_array()?.as_slice() else {
                return None;
            };
            let url =
                reqwest::Url::parse(file.as_dictionary()?.get("relative")?.as_string()?).ok()?;
            Asset::image(url.to_file_path().ok()?)
        }
        "com.apple.wallpaper.choice.aerials" => {
            let id = aerial_id(choice)?;
            let movie = root.join("aerials/videos").join(format!("{id}.mov"));
            movie.is_file().then_some(Asset::Aerial(movie))
        }
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn clone_asset(source: &std::path::Path, dest: &std::path::Path) -> Option<()> {
    use std::{
        ffi::{CString, c_char},
        os::unix::ffi::OsStrExt,
    };
    unsafe extern "C" {
        fn clonefile(src: *const c_char, dst: *const c_char, flags: u32) -> i32;
    }
    let src = CString::new(source.as_os_str().as_bytes()).ok()?;
    let dst = CString::new(dest.as_os_str().as_bytes()).ok()?;
    // Both paths outlive this call. clonefile fails if the target exists
    // or the volume cannot provide an inexpensive copy-on-write clone.
    (unsafe { clonefile(src.as_ptr(), dst.as_ptr(), 0) } == 0).then_some(())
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
fn desktop_choice(store: &plist::Value) -> Option<&plist::Dictionary> {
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
    choice.as_dictionary()
}

#[cfg(target_os = "macos")]
fn aerial_id(choice: &plist::Dictionary) -> Option<String> {
    let config = plist::Value::from_reader(std::io::Cursor::new(
        choice.get("Configuration")?.as_data()?,
    ))
    .ok()?;
    let id = config.as_dictionary()?.get("assetID")?.as_string()?;
    (id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .then(|| id.to_owned())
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
pub fn find() -> Option<Asset> {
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
    Asset::image(PathBuf::from(String::from_utf16(&path[..end]).ok()?))
}

#[cfg(target_os = "linux")]
pub fn find() -> Option<Asset> {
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
    Asset::image(reqwest::Url::parse(&uri).ok()?.to_file_path().ok()?)
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires a supported local macOS wallpaper"]
fn live_desktop_asset() {
    let image = find()
        .and_then(Asset::load)
        .expect("No active wallpaper asset");
    eprintln!("desktop asset {} × {}", image.width(), image.height());
    assert!(image.pixels().any(|p| p != &image[(0, 0)]));
}
