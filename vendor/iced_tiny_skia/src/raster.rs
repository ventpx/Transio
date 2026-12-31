use crate::core::image as raster;
use crate::core::{Rectangle, Size};
use crate::graphics;

use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;

#[derive(Debug)]
pub struct Pipeline {
    cache: RefCell<Cache>,
    opaque: FxHashMap<raster::Id, bool>,
    icons: FxHashMap<(raster::Id, u32, u32), (tiny_skia::Pixmap, u64)>,
    access: u64,
    files: FxHashSet<raster::Id>,
}

impl Pipeline {
    pub fn new() -> Self {
        Self {
            cache: RefCell::new(Cache::default()),
            opaque: FxHashMap::default(),
            icons: FxHashMap::default(),
            access: 0,
            files: FxHashSet::default(),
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
        if let raster::Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
            && *width > 0
            && *height > 0
            && u64::from(*width) * u64::from(*height) == pixels.len() as u64 / 4
            && pixels.len().is_multiple_of(4)
        {
            return Some(Size::new(*width, *height));
        }
        let image = cache.allocate(handle).ok()?;

        Some(Size::new(image.width(), image.height()))
    }

    pub(crate) fn opaque_source<'a>(
        &mut self,
        handle: &'a raster::Handle,
    ) -> Option<tiny_skia::PixmapRef<'a>> {
        let raster::Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
        else {
            return None;
        };
        if u64::from(*width) * u64::from(*height) != pixels.len() as u64 / 4
            || !pixels.len().is_multiple_of(4)
            || !*self
                .opaque
                .entry(handle.id())
                .or_insert_with(|| is_opaque(pixels))
        {
            return None;
        }
        tiny_skia::PixmapRef::from_bytes(pixels, *width, *height)
    }

    pub fn draw(
        &mut self,
        handle: &raster::Handle,
        filter_method: raster::FilterMethod,
        bounds: Rectangle,
        opacity: f32,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        transform: tiny_skia::Transform,
        clip: Option<(&mut crate::clip::Clip<'_>, Rectangle)>,
    ) {
        // Check opacity once per immutable handle. Opaque RGBA is already a
        // valid premultiplied source, even when the preview needs scaling.
        let x = bounds.x * transform.sx + transform.tx;
        let y = bounds.y * transform.sy + transform.ty;
        if matches!(filter_method, raster::FilterMethod::Nearest)
            && opacity == 1.
            && !transform.has_skew()
            && let raster::Handle::Rgba {
                width,
                height,
                pixels: bytes,
                ..
            } = handle
            && *width > 0
            && *height > 0
            && bounds.width * transform.sx > *width as f32
            && bounds.height * transform.sy > *height as f32
            && (*width).max(*height) > 96
            && u64::from(*width) * u64::from(*height) == bytes.len() as u64 / 4
            && bytes.len().is_multiple_of(4)
        {
            let full = Rectangle {
                x,
                y,
                width: bounds.width * transform.sx,
                height: bounds.height * transform.sy,
            };
            let canvas = Rectangle::with_size(Size::new(
                pixels.width() as f32,
                pixels.height() as f32,
            ));
            if let Some(area) = clip
                .as_ref()
                .map_or(canvas, |(_, r)| *r)
                .intersection(&canvas)
                .and_then(|r| r.intersection(&full))
                .and_then(Rectangle::snap)
            {
                enlarge(bytes, Size::new(*width, *height), full, area, pixels);
            }
            return;
        }
        let direct = if opacity == 1. && !transform.has_skew() {
            self.opaque_source(handle)
        } else {
            None
        };
        let cache = self.cache.get_mut();
        if direct.is_some() {
            let _ = cache.hits.insert(handle.id());
        }
        if let Some(source) = direct
            && x >= 0.0
            && y >= 0.0
            && x.fract() == 0.0
            && y.fract() == 0.0
            && bounds.width * transform.sx == source.width() as f32
            && bounds.height * transform.sy == source.height() as f32
            && x + source.width() as f32 <= pixels.width() as f32
            && y + source.height() as f32 <= pixels.height() as f32
        {
            let rgba = source.data();
            let full = Rectangle {
                x,
                y,
                width: source.width() as f32,
                height: source.height() as f32,
            };
            let Some(region) = clip
                .as_ref()
                .map_or(full, |(_, r)| *r)
                .intersection(&full)
                .and_then(Rectangle::snap)
            else {
                return;
            };
            let stride = pixels.width() as usize;
            let out = pixels.data_mut();
            let len = region.width as usize * 4;
            for row in region.y..region.y + region.height {
                let dst = (row as usize * stride + region.x as usize) * 4;
                let src = ((row - y as u32) as usize * source.width() as usize
                    + (region.x - x as u32) as usize)
                    * 4;
                for (dst, src) in out[dst..dst + len]
                    .chunks_exact_mut(4)
                    .zip(rgba[src..src + len].chunks_exact(4))
                {
                    dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
                }
            }
            return;
        }
        let quality = match filter_method {
            raster::FilterMethod::Linear => tiny_skia::FilterQuality::Bilinear,
            raster::FilterMethod::Nearest => tiny_skia::FilterQuality::Nearest,
        };

        // An opaque preview covers each damaged pixel completely. Sample
        // directly into that rectangle, then convert only its RGB channels.
        if let Some(image) = direct
            && let Some((_, clip)) = clip.as_ref()
            && image.width().max(image.height()) > 96
            && bounds.width.max(bounds.height) > 32.
            && transform.sx > 0.
            && transform.sy > 0.
        {
            let canvas = Rectangle::with_size(Size::new(
                pixels.width() as f32,
                pixels.height() as f32,
            ));
            let Some(area) =
                clip.intersection(&canvas).and_then(Rectangle::snap)
            else {
                return;
            };
            let full = Rectangle {
                x,
                y,
                width: bounds.width * transform.sx,
                height: bounds.height * transform.sy,
            };
            // Leave fractional image edges to the regular path rasterizer.
            let dirty = Rectangle::from(area);
            if (dirty.is_within(&full)
                || full.snap().map(Rectangle::from) == Some(full))
                && let Some(area) =
                    dirty.intersection(&full).and_then(Rectangle::snap)
                && let Some(rect) = tiny_skia::Rect::from_xywh(
                    area.x as f32,
                    area.y as f32,
                    area.width as f32,
                    area.height as f32,
                )
            {
                let transform =
                    transform.pre_translate(bounds.x, bounds.y).pre_scale(
                        bounds.width / image.width() as f32,
                        bounds.height / image.height() as f32,
                    );
                pixels.fill_rect(
                    rect,
                    &tiny_skia::Paint {
                        shader: tiny_skia::Pattern::new(
                            image,
                            tiny_skia::SpreadMode::Pad,
                            quality,
                            opacity,
                            transform,
                        ),
                        blend_mode: tiny_skia::BlendMode::Source,
                        anti_alias: false,
                        ..Default::default()
                    },
                    tiny_skia::Transform::identity(),
                    None,
                );
                swap_rb(pixels, area);
                return;
            }
        }
        let Ok(image) = cache.allocate(handle) else {
            return;
        };
        let clip_bounds = clip.as_ref().map(|(_, bounds)| *bounds);
        let clip_mask = clip.and_then(|(mask, bounds)| mask.get(bounds));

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
                let key = (handle.id(), w, h);
                if matches!(handle, raster::Handle::Path(..)) {
                    let _ = self.files.insert(handle.id());
                }
                // Size is part of the key. A toolbar and a menu may draw
                // the same source at different DPIs on alternating paints.
                const MAX_ICONS: usize = 256;
                if self.icons.len() >= MAX_ICONS
                    && !self.icons.contains_key(&key)
                    && let Some(oldest) = self
                        .icons
                        .iter()
                        .min_by_key(|(_, (_, tick))| *tick)
                        .map(|(key, _)| *key)
                {
                    let _ = self.icons.remove(&oldest);
                }
                self.access = self.access.wrapping_add(1);
                let (icon, last) = self
                    .icons
                    .entry(key)
                    .or_insert_with(|| (resize_icon(image, w, h), 0));
                *last = self.access;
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

        // Translate in logical space. Converting to source texels first
        // loses up to one *scaled* texel on either axis.
        let transform = transform
            .pre_translate(bounds.x, bounds.y)
            .pre_scale(width_scale, height_scale);

        // draw_pixmap samples the whole scaled preview even under a small
        // mask. Use its pattern with the same origin, limited to dirty rows.
        if let Some(clip) = clip_bounds
            && !transform.has_skew()
            && transform.sx > 0.0
            && transform.sy > 0.0
            && image.width().max(image.height()) > 96
        {
            let source = Rectangle {
                x: 0.0,
                y: 0.0,
                width: image.width() as f32,
                height: image.height() as f32,
            };
            let clip = clip.expand(1.0);
            let Some(r) = source.intersection(&Rectangle {
                x: (clip.x - transform.tx) / transform.sx,
                y: (clip.y - transform.ty) / transform.sy,
                width: clip.width / transform.sx,
                height: clip.height / transform.sy,
            }) else {
                return;
            };
            if let Some(rect) =
                tiny_skia::Rect::from_xywh(r.x, r.y, r.width, r.height)
            {
                pixels.fill_rect(
                    rect,
                    &tiny_skia::Paint {
                        shader: tiny_skia::Pattern::new(
                            image,
                            tiny_skia::SpreadMode::Pad,
                            quality,
                            opacity,
                            tiny_skia::Transform::identity(),
                        ),
                        anti_alias: false,
                        ..Default::default()
                    },
                    transform,
                    clip_mask,
                );
            }
            return;
        }
        pixels.draw_pixmap(
            0,
            0,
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
        self.opaque.retain(|id, _| cache.hits.contains(id));
        cache.trim();
        // Path IDs name files. Expire their icons with the source pixels.
        if !self.files.is_empty() {
            self.icons.retain(|(id, _, _), _| {
                !self.files.contains(id) || cache.entries.contains_key(id)
            });
            self.files.retain(|id| cache.entries.contains_key(id));
        }
    }
}

// A moving capture stretches a fresh, mostly opaque draft on every frame.
// Reuse each column's nearest sample and only blend at translucent edges.
fn enlarge(
    bytes: &[u8],
    size: Size<u32>,
    full: Rectangle,
    area: Rectangle<u32>,
    pixels: &mut tiny_skia::PixmapMut<'_>,
) {
    let source = bytes.as_chunks::<4>().0;
    let stride = pixels.width() as usize;
    let target = pixels.data_mut().as_chunks_mut::<4>().0;
    let sample = |p: u32, start: f32, length: f32, count: u32| {
        (((p as f32 + 0.5 - start) * count as f32 / length) as u32)
            .min(count - 1) as usize
    };
    let cols: Vec<_> = (area.x..area.x + area.width)
        .map(|x| sample(x, full.x, full.width, size.width))
        .collect();
    let mut opaque_row = None;
    for y in area.y..area.y + area.height {
        let sy = sample(y, full.y, full.height, size.height);
        let row = &source[sy * size.width as usize..];
        let dst = y as usize * stride + area.x as usize;
        // Only an opaque scanline is independent of the background below it.
        if opaque_row == Some(sy) {
            target.copy_within(dst - stride..dst - stride + cols.len(), dst);
            continue;
        }
        opaque_row = Some(sy);
        for (out, &x) in target[dst..dst + cols.len()].iter_mut().zip(&cols) {
            let [r, g, b, a] = row[x];
            if a == 255 {
                *out = [b, g, r, 255];
                continue;
            }
            opaque_row = None;
            if a != 0 {
                let fg =
                    tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply();
                for (c, v) in
                    out.iter_mut().zip([fg.red(), fg.green(), fg.blue(), a])
                {
                    *c = v
                        + ((u16::from(*c) * u16::from(255 - a) + 127) / 255)
                            as u8;
                }
            }
        }
    }
}

fn swap_rb(pixels: &mut tiny_skia::PixmapMut<'_>, area: Rectangle<u32>) {
    let stride = pixels.width() as usize * 4;
    let data = pixels.data_mut();
    for y in area.y..area.y + area.height {
        let start = y as usize * stride + area.x as usize * 4;
        for pixel in
            data[start..start + area.width as usize * 4].chunks_exact_mut(4)
        {
            pixel.swap(0, 2);
        }
    }
}

fn is_opaque(bytes: &[u8]) -> bool {
    const ALPHA: u128 = 0xff00_0000_ff00_0000_ff00_0000_ff00_0000;
    let (blocks, tail) = bytes.as_chunks::<16>();
    blocks
        .iter()
        .fold(ALPHA, |bits, word| bits & u128::from_le_bytes(*word))
        == ALPHA
        && tail.chunks_exact(4).all(|p| p[3] == 255)
}

#[derive(Debug, Default)]
struct Cache {
    entries: FxHashMap<raster::Id, Result<tiny_skia::Pixmap, raster::Error>>,
    hits: FxHashSet<raster::Id>,
}

impl Cache {
    pub fn allocate(
        &mut self,
        handle: &raster::Handle,
    ) -> Result<tiny_skia::PixmapRef<'_>, raster::Error> {
        let id = handle.id();

        let _ = self.hits.insert(id);
        let result = self.entries.entry(id).or_insert_with(|| {
            let image = graphics::image::load(handle)?;
            if image.width() == 0 || image.height() == 0 {
                return Err(raster::Error::Empty);
            }
            let mut pixmap =
                tiny_skia::Pixmap::new(image.width(), image.height())
                    .ok_or(raster::Error::OutOfMemory)?;
            for (out, pixel) in
                pixmap.pixels_mut().iter_mut().zip(image.pixels())
            {
                let [r, g, b, a] = pixel.0;
                *out = tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply();
            }
            Ok(pixmap)
        });
        result
            .as_ref()
            .map(tiny_skia::Pixmap::as_ref)
            .map_err(Clone::clone)
    }

    fn trim(&mut self) {
        // Cache failures for one frame only. A file may become available later.
        self.entries
            .retain(|key, result| result.is_ok() && self.hits.contains(key));
        self.hits.clear();
    }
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
    fn enlarged_draft_clips_and_blends_its_rounded_edges() {
        use crate::core::{Rectangle, Size, image};
        let mut source = [12, 24, 100, 255].repeat(100 * 8);
        source[..4].copy_from_slice(&[0; 4]);
        source[4..8].copy_from_slice(&[0, 0, 255, 128]);
        let handle = image::Handle::from_rgba(100, 8, source);
        let mut pipeline = super::Pipeline::new();
        let mut mask = tiny_skia::Mask::new(250, 32).unwrap();
        let mut clip = crate::clip::Clip::new(&mut mask);
        let bounds = Rectangle {
            x: 2.,
            y: 3.,
            width: 120.,
            height: 10.,
        };
        let mut target = tiny_skia::Pixmap::new(250, 32).unwrap();
        target.fill(tiny_skia::Color::WHITE);
        pipeline.draw(
            &handle,
            image::FilterMethod::Nearest,
            bounds,
            1.,
            &mut target.as_mut(),
            tiny_skia::Transform::from_scale(2., 2.),
            Some((&mut clip, Rectangle::with_size(Size::new(11., 7.)))),
        );
        let at = |x, y| target.pixel(x, y).unwrap();
        let white = at(0, 0);
        assert_eq!(at(4, 6), white);
        assert_eq!(at(6, 6).red(), 255);
        assert_eq!(at(6, 6).green(), 127);
        assert_eq!(at(6, 6).alpha(), 255);
        assert_eq!(at(10, 6).red(), 100);
        assert_eq!(at(10, 6).blue(), 12);
        assert_eq!(at(11, 6), white);
        assert_eq!(at(10, 7), white);
    }

    #[test]
    fn partial_capture_matches_full_frame_with_offset_and_scaling() {
        use crate::core::{Rectangle, image};
        let source = (0..160 * 120)
            .flat_map(|i| [i as u8, (i / 160) as u8, 31, 255])
            .collect::<Vec<_>>();
        let handle = image::Handle::from_rgba(160, 120, source);
        let mut mask = tiny_skia::Mask::new(320, 260).unwrap();
        let mut mask = crate::clip::Clip::new(&mut mask);
        let clip = Rectangle {
            x: 87.,
            y: 63.,
            width: 55.,
            height: 32.,
        };
        for scale in [1., 1.25, 0.75] {
            let mut full = tiny_skia::Pixmap::new(320, 260).unwrap();
            let mut partial = full.clone();
            let mut pipeline = super::Pipeline::new();
            let bounds = Rectangle {
                x: 12.,
                y: 16.,
                width: 160.,
                height: 120.,
            };
            for (dst, region) in
                [(&mut partial, Some((&mut mask, clip))), (&mut full, None)]
            {
                let clipped = region.is_some();
                pipeline.draw(
                    &handle,
                    image::FilterMethod::Linear,
                    bounds,
                    1.,
                    &mut dst.as_mut(),
                    tiny_skia::Transform::from_scale(scale, scale),
                    region,
                );
                if clipped || scale == 1. {
                    assert!(pipeline.cache.borrow().entries.is_empty());
                }
            }
            for y in 63..95 {
                for x in 87..142 {
                    assert_eq!(partial.pixel(x, y), full.pixel(x, y));
                }
            }
            assert_eq!(partial.pixel(86, 70).unwrap().alpha(), 0);
            assert_eq!(partial.pixel(142, 70).unwrap().alpha(), 0);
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
        let mut mask = crate::clip::Clip::new(&mut mask);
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

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn alternating_sizes_survive_partial_repaints_and_stay_bounded() {
        let mut pipeline = Pipeline::new();
        let mut canvas = tiny_skia::Pixmap::new(32, 32).unwrap();
        let image = || raster::Handle::from_rgba(8, 8, vec![240; 256]);
        let handle = image();
        let mut draw =
            |pipeline: &mut Pipeline, handle: &raster::Handle, size| {
                pipeline.draw(
                    handle,
                    raster::FilterMethod::Linear,
                    Rectangle::with_size(Size::new(size, size)),
                    1.,
                    &mut canvas.as_mut(),
                    tiny_skia::Transform::identity(),
                    None,
                );
                pipeline.trim_cache();
            };
        for size in [5., 8., 5.] {
            draw(&mut pipeline, &handle, size);
        }
        pipeline.trim_cache();
        assert_eq!(pipeline.icons.len(), 2);
        for _ in 0..300 {
            draw(&mut pipeline, &image(), 4.);
            draw(&mut pipeline, &handle, 5.);
        }
        assert_eq!(pipeline.icons.len(), 256);
        assert!(pipeline.icons.contains_key(&(handle.id(), 5, 5)));
    }
}
