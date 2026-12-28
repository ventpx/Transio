//! X11 freezes each RandR output before opening any windows. On Wayland,
//! selection and color sampling are delegated to the compositor.
use super::*;
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{ConnectionExt as _, MapState},
    },
};

pub fn pixels(root: u32, b: Rectangle) -> Result<RgbaImage, String> {
    let (conn, _) = x11rb::connect(None).map_err(err)?;
    let (image, id) = x11rb::image::Image::get(
        &conn,
        root,
        b.x as i16,
        b.y as i16,
        b.width as u16,
        b.height as u16,
    )
    .map_err(err)?;
    let visual = conn
        .setup()
        .roots
        .iter()
        .flat_map(|r| &r.allowed_depths)
        .flat_map(|d| &d.visuals)
        .find(|v| v.visual_id == id)
        .ok_or("Unknown X11 visual")?;
    let layout = x11rb::image::PixelLayout::from_visual_type(*visual).map_err(err)?;
    Ok(RgbaImage::from_fn(
        image.width().into(),
        image.height().into(),
        |x, y| {
            let (r, g, b) = layout.decode(image.get_pixel(x as u16, y as u16));
            image::Rgba([(r >> 8) as u8, (g >> 8) as u8, (b >> 8) as u8, 255])
        },
    ))
}

pub fn screens() -> Result<Vec<Screen>, String> {
    let (conn, index) = x11rb::connect(None).map_err(err)?;
    let display = &conn.setup().roots[index];
    let root = display.root;
    let children = conn
        .query_tree(root)
        .map_err(err)?
        .reply()
        .map_err(err)?
        .children;
    let visible: Vec<_> = children
        .into_iter()
        .rev()
        .filter_map(|w| {
            if conn.get_window_attributes(w).ok()?.reply().ok()?.map_state != MapState::VIEWABLE {
                return None;
            }
            let g = conn.get_geometry(w).ok()?.reply().ok()?;
            (g.width > 24 && g.height > 24).then_some(Rectangle {
                x: g.x.into(),
                y: g.y.into(),
                width: g.width.into(),
                height: g.height.into(),
            })
        })
        .collect();
    let mut monitors: Vec<_> = conn
        .randr_get_monitors(root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .into_iter()
        .flat_map(|r| r.monitors)
        .map(|m| Rectangle {
            x: m.x.into(),
            y: m.y.into(),
            width: m.width.into(),
            height: m.height.into(),
        })
        .collect();
    if monitors.is_empty() {
        monitors.push(Rectangle::with_size(Size::new(
            display.width_in_pixels.into(),
            display.height_in_pixels.into(),
        )))
    }
    monitors
        .into_iter()
        .map(|bounds| {
            let windows = visible
                .iter()
                .filter_map(|r| r.intersection(&bounds))
                .map(|r| Rectangle {
                    x: r.x - bounds.x,
                    y: r.y - bounds.y,
                    ..r
                })
                .collect();
            Ok(Screen {
                monitor: root,
                bounds,
                windows,
                pixels: Arc::new(pixels(root, bounds)?),
            })
        })
        .collect()
}

pub async fn portal() -> Result<Option<Source>, String> {
    let reply = ashpd::desktop::screenshot::Screenshot::request()
        .interactive(true)
        .send()
        .await
        .map_err(err)?
        .response()
        .map_err(err)?;
    let path = reply
        .uri()
        .to_file_path()
        .map_err(|_| "Invalid screenshot URI")?;
    tokio::task::spawn_blocking(move || {
        native::decode(&path).map(|img| Some(Source::Portal(path, Arc::new(img))))
    })
    .await
    .map_err(err)?
}
pub async fn pick() -> Option<String> {
    let color = ashpd::desktop::Color::pick()
        .send()
        .await
        .ok()?
        .response()
        .ok()?;
    let [r, g, b] = [color.red(), color.green(), color.blue()].map(|v| (v * 255.).round() as u8);
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}
