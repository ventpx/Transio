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
        let (image, _) = cache.allocate(handle)?;

        #[allow(unsafe_code)]
        Ok(unsafe {
            raster::allocate(handle, Size::new(image.width(), image.height()))
        })
    }

    pub fn dimensions(&self, handle: &raster::Handle) -> Option<Size<u32>> {
        let mut cache = self.cache.borrow_mut();
        let (image, _) = cache.allocate(handle).ok()?;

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

        let Ok((image, opaque)) = cache.allocate(handle) else {
            return;
        };

        // A screen capture already matches the physical framebuffer. Avoid
        // sampling and blending every pixel again while the selection moves.
        if opaque
            && opacity == 1.0
            && clip_mask.is_none()
            && bounds.x == 0.0
            && bounds.y == 0.0
            && !transform.has_skew()
            && !transform.has_translate()
            && bounds.width * transform.sx == image.width() as f32
            && bounds.height * transform.sy == image.height() as f32
            && image.width() == pixels.width()
            && image.height() == pixels.height()
        {
            pixels.data_mut().copy_from_slice(image.data());
            return;
        }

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
    entries: FxHashMap<raster::Id, Result<Entry, raster::Error>>,
    hits: FxHashSet<raster::Id>,
}

impl Cache {
    pub fn allocate(
        &mut self,
        handle: &raster::Handle,
    ) -> Result<(tiny_skia::PixmapRef<'_>, bool), raster::Error> {
        let id = handle.id();

        if let hash_map::Entry::Vacant(entry) = self.entries.entry(id) {
            let image = match graphics::image::load(handle) {
                Ok(image) => image,
                Err(error) => {
                    let _ = entry.insert(Err(error.clone()));

                    return Err(error);
                }
            };

            if image.width() == 0 || image.height() == 0 {
                return Err(raster::Error::Empty);
            }

            let mut buffer =
                vec![0u32; image.width() as usize * image.height() as usize];

            let mut opaque = true;
            for (i, pixel) in image.pixels().enumerate() {
                let [r, g, b, a] = pixel.0;
                opaque &= a == 255;

                buffer[i] = bytemuck::cast(
                    tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply(),
                );
            }

            let _ = entry.insert(Ok(Entry {
                width: image.width(),
                height: image.height(),
                pixels: buffer,
                opaque,
            }));
        }

        let _ = self.hits.insert(id);

        self.entries
            .get(&id)
            .unwrap()
            .as_ref()
            .map(|entry| {
                let image = tiny_skia::PixmapRef::from_bytes(
                    bytemuck::cast_slice(&entry.pixels),
                    entry.width,
                    entry.height,
                )
                .expect("Build pixmap from image bytes");
                (image, entry.opaque)
            })
            .map_err(Clone::clone)
    }

    fn trim(&mut self) {
        self.entries.retain(|key, _| self.hits.contains(key));
        self.hits.clear();
    }
}

#[derive(Debug)]
struct Entry {
    opaque: bool,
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
    fn screen_backdrop_preserves_channels_and_composites_transparency() {
        use crate::core::{Rectangle, Size, image};
        let mut pipeline = super::Pipeline::new();
        for (alpha, opacity) in [(255, 1.0), (0, 1.0), (255, 0.0)] {
            let mut source = [7, 29, 113, 255].repeat(80 * 48);
            source[3] = alpha;
            let handle = image::Handle::from_rgba(80, 48, source);
            let mut pixels = tiny_skia::Pixmap::new(80, 48).unwrap();
            pixels.fill(tiny_skia::Color::WHITE);
            pipeline.draw(
                &handle,
                image::FilterMethod::Linear,
                Rectangle::with_size(Size::new(40., 24.)),
                opacity,
                &mut pixels.as_mut(),
                tiny_skia::Transform::from_scale(2., 2.),
                None,
            );
            let bgra = [113, 29, 7, 255];
            let white = [255; 4];
            let last = if opacity == 1.0 { bgra } else { white };
            assert_eq!(
                pixels.data()[..4],
                if alpha == 0 { white } else { last }
            );
            assert_eq!(pixels.data()[80 * 48 * 4 - 4..], last);
        }
    }

    #[test]
    fn invalid_image_can_be_measured_more_than_once() {
        let handle = super::raster::Handle::from_bytes(vec![0u8; 8]);
        let pipeline = super::Pipeline::new();
        assert!(pipeline.dimensions(&handle).is_none());
        assert!(pipeline.dimensions(&handle).is_none());
    }

    #[test]
    fn image_respects_local_clip_during_partial_repaint() {
        use crate::core::{Rectangle, Transformation, image};
        let mut engine = crate::engine::Engine::new();
        let mut pixels = tiny_skia::Pixmap::new(16, 16).unwrap();
        let mut mask = tiny_skia::Mask::new(16, 16).unwrap();
        let bounds = Rectangle::with_size(crate::core::Size::new(16., 16.));
        let clip_bounds = bounds.shrink(4.);
        let damage = Rectangle {
            width: 8.,
            ..bounds
        };
        crate::engine::adjust_clip_mask(&mut mask, damage);
        let image = crate::graphics::Image::Raster {
            image: image::Image::new(image::Handle::from_rgba(
                16,
                16,
                vec![255; 1024],
            )),
            bounds,
            clip_bounds,
        };
        engine.draw_image(
            &image,
            Transformation::IDENTITY,
            &mut pixels.as_mut(),
            &mut mask,
            damage,
        );
        assert_eq!(pixels.pixel(5, 5).unwrap().alpha(), 255);
        assert_eq!(pixels.pixel(1, 5).unwrap().alpha(), 0);
        assert_eq!(pixels.pixel(9, 5).unwrap().alpha(), 0);
    }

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
