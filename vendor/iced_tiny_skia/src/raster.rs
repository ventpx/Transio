use crate::core::image as raster;
use crate::core::{Rectangle, Size};
use crate::graphics;

use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::collections::hash_map;

#[derive(Debug)]
pub struct Pipeline {
    cache: RefCell<Cache>,
    icons: FxHashMap<raster::Id, tiny_skia::Pixmap>,
}

impl Pipeline {
    pub fn new() -> Self {
        Self {
            cache: RefCell::new(Cache::default()),
            icons: FxHashMap::default(),
        }
    }

    pub fn load(
        &self,
        handle: &raster::Handle,
    ) -> Result<raster::Allocation, raster::Error> {
        let mut cache = self.cache.borrow_mut();
        let image = cache.allocate(handle)?;

        #[allow(unsafe_code)]
        Ok(unsafe {
            raster::allocate(handle, Size::new(image.width(), image.height()))
        })
    }

    pub fn dimensions(&self, handle: &raster::Handle) -> Option<Size<u32>> {
        let mut cache = self.cache.borrow_mut();
        let image = cache.allocate(handle).ok()?;

        Some(Size::new(image.width(), image.height()))
    }

    pub fn draw(
        &mut self,
        handle: &raster::Handle,
        filter_method: raster::FilterMethod,
        bounds: Rectangle,
        opacity: f32,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        transform: tiny_skia::Transform,
        clip_mask: Option<&tiny_skia::Mask>,
    ) {
        let mut cache = self.cache.borrow_mut();

        let Ok(image) = cache.allocate(handle) else {
            return;
        };

        // Only small, unrotated controls. Never resample whole windows or
        // change the sampling of nearest-neighbor and zoomable content.
        if matches!(filter_method, raster::FilterMethod::Linear)
            && !transform.has_skew()
            && bounds.width.max(bounds.height) <= 32.0
        {
            let w = (bounds.width * transform.sx).round() as u32;
            let h = (bounds.height * transform.sy).round() as u32;
            if w > 0
                && h > 0
                && w <= image.width()
                && h <= image.height()
                && w.max(h) <= 96
                && image.width().max(image.height()) <= 1024
            {
                let icon = self
                    .icons
                    .entry(handle.id())
                    .or_insert_with(|| resize_icon(image, w, h));
                if icon.width() != w || icon.height() != h {
                    *icon = resize_icon(image, w, h);
                }
                pixels.draw_pixmap(
                    (bounds.x * transform.sx + transform.tx).round() as i32,
                    (bounds.y * transform.sy + transform.ty).round() as i32,
                    icon.as_ref(),
                    &tiny_skia::PixmapPaint {
                        opacity,
                        ..Default::default()
                    },
                    tiny_skia::Transform::identity(),
                    clip_mask,
                );
                return;
            }
        }

        let width_scale = bounds.width / image.width() as f32;
        let height_scale = bounds.height / image.height() as f32;

        let transform = transform.pre_scale(width_scale, height_scale);

        let quality = match filter_method {
            raster::FilterMethod::Linear => tiny_skia::FilterQuality::Bilinear,
            raster::FilterMethod::Nearest => tiny_skia::FilterQuality::Nearest,
        };

        pixels.draw_pixmap(
            (bounds.x / width_scale) as i32,
            (bounds.y / height_scale) as i32,
            image,
            &tiny_skia::PixmapPaint {
                quality,
                opacity,
                ..Default::default()
            },
            transform,
            clip_mask,
        );
    }

    pub fn trim_cache(&mut self) {
        let cache = self.cache.get_mut();
        self.icons.retain(|id, _| cache.hits.contains(id));
        cache.trim();
    }
}

#[derive(Debug, Default)]
struct Cache {
    entries: FxHashMap<raster::Id, Option<Entry>>,
    hits: FxHashSet<raster::Id>,
}

impl Cache {
    pub fn allocate(
        &mut self,
        handle: &raster::Handle,
    ) -> Result<tiny_skia::PixmapRef<'_>, raster::Error> {
        let id = handle.id();

        if let hash_map::Entry::Vacant(entry) = self.entries.entry(id) {
            let image = match graphics::image::load(handle) {
                Ok(image) => image,
                Err(error) => {
                    let _ = entry.insert(None);

                    return Err(error);
                }
            };

            if image.width() == 0 || image.height() == 0 {
                return Err(raster::Error::Empty);
            }

            let mut buffer =
                vec![0u32; image.width() as usize * image.height() as usize];

            for (i, pixel) in image.pixels().enumerate() {
                let [r, g, b, a] = pixel.0;

                buffer[i] = bytemuck::cast(
                    tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply(),
                );
            }

            let _ = entry.insert(Some(Entry {
                width: image.width(),
                height: image.height(),
                pixels: buffer,
            }));
        }

        let _ = self.hits.insert(id);

        Ok(self
            .entries
            .get(&id)
            .unwrap()
            .as_ref()
            .map(|entry| {
                tiny_skia::PixmapRef::from_bytes(
                    bytemuck::cast_slice(&entry.pixels),
                    entry.width,
                    entry.height,
                )
                .expect("Build pixmap from image bytes")
            })
            .expect("Image should be allocated"))
    }

    fn trim(&mut self) {
        self.entries.retain(|key, _| self.hits.contains(key));
        self.hits.clear();
    }
}

#[derive(Debug)]
struct Entry {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

// Input is already premultiplied (BGRA on softbuffer). Filtering all four
// channels together avoids dark fringes around transparent symbols.
fn resize_icon(
    image: tiny_skia::PixmapRef<'_>,
    w: u32,
    h: u32,
) -> tiny_skia::Pixmap {
    use image::{ImageBuffer, Rgba, imageops};
    let source = ImageBuffer::<Rgba<u8>, _>::from_raw(
        image.width(),
        image.height(),
        image.data(),
    )
    .expect("Valid pixmap");
    let mut resized =
        imageops::resize(&source, w, h, imageops::FilterType::Lanczos3);
    for pixel in resized.pixels_mut() {
        let a = pixel[3];
        for channel in &mut pixel.0[..3] {
            *channel = (*channel).min(a);
        }
    }
    tiny_skia::Pixmap::from_vec(
        resized.into_raw(),
        tiny_skia::IntSize::from_wh(w, h).expect("Nonempty icon"),
    )
    .expect("Valid resized icon")
}

#[cfg(test)]
mod tests {
    #[test]
    fn thin_lines_survive_minification_with_valid_premultiplied_alpha() {
        let mut source = tiny_skia::Pixmap::new(64, 64).unwrap();
        for row in source.data_mut().chunks_exact_mut(64 * 4) {
            row[96..100].copy_from_slice(&[255, 128, 0, 255]);
        }
        let icon = super::resize_icon(source.as_ref(), 16, 16);
        assert!(
            icon.pixels()
                .iter()
                .any(|p| p.alpha() > 0 && p.alpha() < 255)
        );
        assert!(
            icon.pixels()
                .iter()
                .all(|p| p.red() <= p.alpha() && p.green() <= p.alpha())
        );
    }
}
