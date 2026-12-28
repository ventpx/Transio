use crate::core::alignment;
use crate::core::text::{Alignment, Shaping};
use crate::core::{Color, Font, Pixels, Point, Rectangle, Transformation};
use crate::graphics::text::cache::{self, Cache};
use crate::graphics::text::editor;
use crate::graphics::text::font_system;
use crate::graphics::text::paragraph;

use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::hash_map;

#[derive(Debug)]
pub struct Pipeline {
    glyph_cache: GlyphCache,
    cache: RefCell<Cache>,
}

impl Pipeline {
    pub fn new() -> Self {
        Pipeline {
            glyph_cache: GlyphCache::new(),
            cache: RefCell::new(Cache::new()),
        }
    }

    // TODO: Shared engine
    #[allow(dead_code)]
    pub fn load_font(&mut self, bytes: Cow<'static, [u8]>) {
        font_system()
            .write()
            .expect("Write font system")
            .load_font(bytes);

        self.cache = RefCell::new(Cache::new());
    }

    pub fn draw_paragraph(
        &mut self,
        paragraph: &paragraph::Weak,
        position: Point,
        color: Color,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip_mask: crate::clip::Section<'_, '_>,
        transformation: Transformation,
    ) {
        let Some(paragraph) = paragraph.upgrade() else {
            return;
        };

        let mut font_system = font_system().write().expect("Write font system");

        draw(
            font_system.raw(),
            &mut self.glyph_cache,
            paragraph.buffer(),
            position,
            color,
            pixels,
            clip_mask,
            transformation,
        );
    }

    pub fn draw_editor(
        &mut self,
        editor: &editor::Weak,
        position: Point,
        color: Color,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip_mask: crate::clip::Section<'_, '_>,
        transformation: Transformation,
    ) {
        let Some(editor) = editor.upgrade() else {
            return;
        };

        let mut font_system = font_system().write().expect("Write font system");

        draw(
            font_system.raw(),
            &mut self.glyph_cache,
            editor.buffer(),
            position,
            color,
            pixels,
            clip_mask,
            transformation,
        );
    }

    pub fn draw_cached(
        &mut self,
        content: &str,
        bounds: Rectangle,
        color: Color,
        size: Pixels,
        line_height: Pixels,
        font: Font,
        align_x: Alignment,
        align_y: alignment::Vertical,
        shaping: Shaping,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip_mask: crate::clip::Section<'_, '_>,
        transformation: Transformation,
    ) {
        let line_height = f32::from(line_height);

        let mut font_system = font_system().write().expect("Write font system");
        let font_system = font_system.raw();

        let key = cache::Key {
            bounds: bounds.size(),
            content,
            font,
            size: size.into(),
            line_height,
            shaping,
            align_x,
        };

        let (_, entry) = self.cache.get_mut().allocate(font_system, key);

        let width = entry.min_bounds.width;
        let height = entry.min_bounds.height;

        let x = match align_x {
            Alignment::Default | Alignment::Left | Alignment::Justified => {
                bounds.x
            }
            Alignment::Center => bounds.x - width / 2.0,
            Alignment::Right => bounds.x - width,
        };

        let y = match align_y {
            alignment::Vertical::Top => bounds.y,
            alignment::Vertical::Center => bounds.y - height / 2.0,
            alignment::Vertical::Bottom => bounds.y - height,
        };

        draw(
            font_system,
            &mut self.glyph_cache,
            &entry.buffer,
            Point::new(x, y),
            color,
            pixels,
            clip_mask,
            transformation,
        );
    }

    pub fn draw_raw(
        &mut self,
        buffer: &cosmic_text::Buffer,
        position: Point,
        color: Color,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip_mask: crate::clip::Section<'_, '_>,
        transformation: Transformation,
    ) {
        let mut font_system = font_system().write().expect("Write font system");

        draw(
            font_system.raw(),
            &mut self.glyph_cache,
            buffer,
            position,
            color,
            pixels,
            clip_mask,
            transformation,
        );
    }

    pub fn trim_cache(&mut self) {
        self.cache.get_mut().trim();
        self.glyph_cache.trim();
    }
}

fn draw(
    font_system: &mut cosmic_text::FontSystem,
    glyph_cache: &mut GlyphCache,
    buffer: &cosmic_text::Buffer,
    position: Point,
    color: Color,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    mut clip: crate::clip::Section<'_, '_>,
    transformation: Transformation,
) {
    let position = position * transformation;

    for run in buffer.layout_runs() {
        for glyph in run.glyphs {
            let physical_glyph = glyph.physical(
                (position.x, position.y),
                transformation.scale_factor(),
            );

            if let Some((buffer, placement)) = glyph_cache.allocate(
                physical_glyph.cache_key,
                glyph.color_opt.map(from_color).unwrap_or(color),
                font_system,
            ) {
                let x = physical_glyph.x.saturating_add(placement.left);
                let y = physical_glyph
                    .y
                    .saturating_sub(placement.top)
                    .saturating_add(
                        (run.line_y * transformation.scale_factor()).round()
                            as i32,
                    );
                let ink = Rectangle {
                    x: x as f32,
                    y: y as f32,
                    width: placement.width as f32,
                    height: placement.height as f32,
                };
                if !ink.intersects(&clip.bounds) {
                    continue;
                }
                let clip_mask = if ink.is_within(&clip.bounds) {
                    None
                } else {
                    clip.mask()
                };
                let pixmap = tiny_skia::PixmapRef::from_bytes(
                    buffer,
                    placement.width,
                    placement.height,
                )
                .expect("Create glyph pixel map");

                let opacity = color.a
                    * glyph
                        .color_opt
                        .map(|c| c.a() as f32 / 255.0)
                        .unwrap_or(1.0);

                pixels.draw_pixmap(
                    x,
                    y,
                    pixmap,
                    &tiny_skia::PixmapPaint {
                        opacity,
                        ..tiny_skia::PixmapPaint::default()
                    },
                    tiny_skia::Transform::identity(),
                    clip_mask,
                );
            }
        }
    }
}

fn from_color(color: cosmic_text::Color) -> Color {
    let [r, g, b, a] = color.as_rgba();

    Color::from_rgba8(r, g, b, a as f32 / 255.0)
}

#[derive(Debug)]
struct GlyphCache {
    swash: cosmic_text::SwashCache,
    entries: FxHashMap<
        (cosmic_text::CacheKey, [u8; 3]),
        (Vec<u32>, cosmic_text::Placement),
    >,
    recently_used: FxHashSet<(cosmic_text::CacheKey, [u8; 3])>,
    trim_count: usize,
    pixel_count: usize,
}

impl GlyphCache {
    const TRIM_INTERVAL: usize = 300;
    const CAPACITY_LIMIT: usize = 16 * 1024;
    // Large font sizes and color glyphs can exhaust a count-only budget.
    const MAX_PIXELS: usize = 4 * 1024 * 1024;

    fn new() -> Self {
        Self {
            swash: cosmic_text::SwashCache::new(),
            entries: FxHashMap::default(),
            recently_used: FxHashSet::default(),
            trim_count: 0,
            pixel_count: 0,
        }
    }

    fn allocate(
        &mut self,
        cache_key: cosmic_text::CacheKey,
        color: Color,
        font_system: &mut cosmic_text::FontSystem,
    ) -> Option<(&[u8], cosmic_text::Placement)> {
        let [r, g, b, _a] = color.into_rgba8();
        let key = (cache_key, [r, g, b]);

        if let hash_map::Entry::Vacant(entry) = self.entries.entry(key) {
            // TODO: Outline support
            let image = crate::coverage::rasterize(
                &mut self.swash,
                font_system,
                cache_key,
            )?;

            let buffer = glyph_pixels(&image, [r, g, b])?;
            self.pixel_count += buffer.len();
            let _ = entry.insert((buffer, image.placement));
        }

        let _ = self.recently_used.insert(key);

        // Remember empty masks too, so spaces need no new rasterization.
        self.entries
            .get(&key)
            .filter(|(buffer, _)| !buffer.is_empty())
            .map(|(buffer, placement)| {
                (bytemuck::cast_slice(buffer.as_slice()), *placement)
            })
    }

    pub fn trim(&mut self) {
        self.trim_count += 1;
        if self.trim_count >= Self::TRIM_INTERVAL
            || self.entries.len() > Self::CAPACITY_LIMIT
            || self.pixel_count > Self::MAX_PIXELS
        {
            let mut retained = 0;
            let mut pixels = 0;
            self.entries.retain(|key, (buffer, _)| {
                if retained >= Self::CAPACITY_LIMIT
                    || pixels + buffer.len() > Self::MAX_PIXELS
                    || !self.recently_used.contains(key)
                {
                    return false;
                }
                retained += 1;
                pixels += buffer.len();
                true
            });
            self.pixel_count = pixels;
            self.recently_used.clear();
            self.entries.shrink_to(Self::CAPACITY_LIMIT);
            self.recently_used.shrink_to(Self::CAPACITY_LIMIT);
            self.trim_count = 0;
        }
    }
}

fn glyph_pixels(
    image: &cosmic_text::SwashImage,
    [r, g, b]: [u8; 3],
) -> Option<Vec<u32>> {
    use cosmic_text::SwashContent;
    let count = (image.placement.width as usize)
        .checked_mul(image.placement.height as usize)?;
    let channels = if image.content == SwashContent::Mask {
        1
    } else {
        4
    };
    if image.data.len() != count.checked_mul(channels)? {
        return None;
    }
    Some(
        image
            .data
            .chunks_exact(channels)
            .map(|sample| {
                let color = match image.content {
                    SwashContent::Mask => {
                        tiny_skia::ColorU8::from_rgba(b, g, r, sample[0])
                    }
                    SwashContent::Color => tiny_skia::ColorU8::from_rgba(
                        sample[2], sample[1], sample[0], sample[3],
                    ),
                    // Panels may be RGB, BGR or rotated. Collapse the three coverages
                    // to neutral alpha instead of dropping the glyph or adding fringes.
                    SwashContent::SubpixelMask => {
                        let coverage = (u16::from(sample[0])
                            + u16::from(sample[1])
                            + u16::from(sample[2])
                            + 1)
                            / 3;
                        tiny_skia::ColorU8::from_rgba(b, g, r, coverage as u8)
                    }
                };
                bytemuck::cast(color.premultiply())
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subpixel_coverage_produces_neutral_ink_and_rejects_short_data() {
        let mut image = cosmic_text::SwashImage::new();
        image.placement.width = 1;
        image.placement.height = 1;
        image.content = cosmic_text::SwashContent::SubpixelMask;
        image.data = vec![255, 0, 0, 0];
        let pixels = glyph_pixels(&image, [255; 3]).unwrap();
        assert_eq!(pixels[0].to_ne_bytes(), [85; 4]);
        image.data.truncate(3);
        assert!(glyph_pixels(&image, [255; 3]).is_none());
    }
}
