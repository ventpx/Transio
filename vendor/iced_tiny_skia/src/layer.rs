use crate::Primitive;
use crate::core::renderer::Quad;
use crate::core::{
    self, Background, Color, Point, Rectangle, Svg, Transformation,
};
use crate::graphics::damage;
use crate::graphics::layer;
use crate::graphics::text::{Editor, Paragraph, Text};
use crate::graphics::{self, Image};

use std::sync::Arc;

pub type Stack = layer::Stack<Layer>;

#[derive(Debug, Clone)]
pub struct Layer {
    pub bounds: Rectangle,
    pub quads: Vec<(Quad, Background)>,
    pub primitives: Vec<Item<Primitive>>,
    pub images: Vec<Image>,
    pub text: Vec<Item<Text>>,
}

impl Layer {
    pub fn draw_quad(
        &mut self,
        mut quad: Quad,
        background: Background,
        transformation: Transformation,
    ) {
        let scale = transformation.scale_factor();
        quad.bounds = quad.bounds * transformation;
        quad.border.width *= scale;
        quad.border.radius = quad.border.radius * scale;
        quad.shadow.offset = quad.shadow.offset * scale;
        quad.shadow.blur_radius *= scale;
        self.quads.push((quad, background));
    }

    pub fn draw_paragraph(
        &mut self,
        paragraph: &Paragraph,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        let paragraph = Text::Paragraph {
            paragraph: paragraph.downgrade(),
            position,
            color,
            clip_bounds,
            transformation,
        };

        self.text.push(Item::Live(paragraph));
    }

    pub fn draw_editor(
        &mut self,
        editor: &Editor,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        let editor = Text::Editor {
            editor: editor.downgrade(),
            position,
            color,
            clip_bounds,
            transformation,
        };

        self.text.push(Item::Live(editor));
    }

    pub fn draw_text(
        &mut self,
        text: core::Text,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        let text = Text::Cached {
            content: text.content,
            bounds: Rectangle::new(position, text.bounds) * transformation,
            color,
            size: text.size * transformation.scale_factor(),
            line_height: text.line_height.to_absolute(text.size)
                * transformation.scale_factor(),
            font: text.font,
            align_x: text.align_x,
            align_y: text.align_y,
            shaping: text.shaping,
            clip_bounds: clip_bounds * transformation,
        };

        self.text.push(Item::Live(text));
    }

    pub fn draw_text_raw(
        &mut self,
        raw: graphics::text::Raw,
        transformation: Transformation,
    ) {
        let raw = Text::Raw {
            raw,
            transformation,
        };

        self.text.push(Item::Live(raw));
    }

    pub fn draw_text_group(
        &mut self,
        text: Vec<Text>,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        self.text.push(Item::Group(
            text,
            clip_bounds * transformation,
            transformation,
        ));
    }

    pub fn draw_text_cache(
        &mut self,
        text: Arc<[Text]>,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        self.text.push(Item::Cached(
            text,
            clip_bounds * transformation,
            transformation,
        ));
    }

    pub fn draw_image(&mut self, image: Image, transformation: Transformation) {
        match image {
            Image::Raster {
                image,
                bounds,
                clip_bounds,
            } => {
                self.draw_raster(image, bounds, clip_bounds, transformation);
            }
            Image::Vector {
                svg,
                bounds,
                clip_bounds,
            } => {
                self.draw_svg(svg, bounds, clip_bounds, transformation);
            }
        }
    }

    pub fn draw_raster(
        &mut self,
        image: core::Image,
        bounds: Rectangle,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        let image = Image::Raster {
            image: core::Image {
                border_radius: image.border_radius
                    * transformation.scale_factor(),
                ..image
            },
            bounds: bounds * transformation,
            clip_bounds: clip_bounds * transformation,
        };

        self.images.push(image);
    }

    pub fn draw_svg(
        &mut self,
        svg: Svg,
        bounds: Rectangle,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        let svg = Image::Vector {
            svg,
            bounds: bounds * transformation,
            clip_bounds: clip_bounds * transformation,
        };

        self.images.push(svg);
    }

    pub fn draw_primitive_group(
        &mut self,
        primitives: Vec<Primitive>,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        self.primitives.push(Item::Group(
            primitives,
            clip_bounds * transformation,
            transformation,
        ));
    }

    pub fn draw_primitive_cache(
        &mut self,
        primitives: Arc<[Primitive]>,
        clip_bounds: Rectangle,
        transformation: Transformation,
    ) {
        self.primitives.push(Item::Cached(
            primitives,
            clip_bounds * transformation,
            transformation,
        ));
    }

    pub fn damage(previous: &Self, current: &Self) -> Vec<Rectangle> {
        if previous.bounds != current.bounds {
            return vec![previous.bounds, current.bounds];
        }

        let mut damage = damage::list(
            &previous.quads,
            &current.quads,
            |(quad, _)| {
                crate::engine::shadow_bounds(quad)
                    .map_or(quad.bounds, |shadow| quad.bounds.union(&shadow))
                    .expand(1.0)
                    .intersection(&current.bounds)
                    .into_iter()
                    .collect()
            },
            |(quad_a, background_a), (quad_b, background_b)| {
                quad_a == quad_b && background_a == background_b
            },
        );

        // Compare the group transform and clip too. Moving a cached run
        // changes both its old and new coverage even if the string is equal.
        let text = damage::list(
            &previous.text,
            &current.text,
            |item| {
                item.as_slice()
                    .iter()
                    .filter_map(|text| match text {
                        Text::Raw {
                            raw,
                            transformation,
                        } => Some(raw.clip_bounds * *transformation),
                        // Cached text can be anchored at its center or right
                        // edge. Its measured width is only known during layout.
                        Text::Cached {
                            align_x,
                            align_y,
                            clip_bounds,
                            ..
                        } if matches!(
                            align_x,
                            core::text::Alignment::Center
                                | core::text::Alignment::Right
                        ) || *align_y
                            != core::alignment::Vertical::Top =>
                        {
                            Some(*clip_bounds)
                        }
                        _ => text
                            .visible_bounds()
                            .map(|bounds| bounds.expand(2.0)),
                    })
                    .map(|bounds| bounds * item.transformation())
                    .filter_map(|bounds| bounds.intersection(&current.bounds))
                    .filter_map(|bounds| {
                        bounds.intersection(&item.clip_bounds())
                    })
                    .collect()
            },
            |a, b| {
                a.transformation() == b.transformation()
                    && a.clip_bounds() == b.clip_bounds()
                    && a.as_slice() == b.as_slice()
            },
        );

        let bounds = |item: &Item<Primitive>| match item {
            Item::Live(primitive) => vec![primitive.visible_bounds()],
            Item::Group(primitives, clip, transform) => primitives
                .iter()
                .filter_map(|p| {
                    (p.visible_bounds() * *transform)
                        .expand(1.0)
                        .intersection(clip)
                })
                .collect(),
            Item::Cached(_, bounds, _) => vec![*bounds],
        };
        let primitives = damage::diff(
            &previous.primitives,
            &current.primitives,
            bounds,
            |a, b| match (a, b) {
                (Item::Live(a), Item::Live(b)) if a == b => vec![],
                (Item::Cached(a, ba, ta), Item::Cached(b, bb, tb))
                    if Arc::ptr_eq(a, b) && ba == bb && ta == tb =>
                {
                    vec![]
                }
                (Item::Group(a, ba, ta), Item::Group(b, bb, tb))
                    if ba == bb && ta == tb =>
                {
                    damage::diff(
                        a,
                        b,
                        |p| vec![p.visible_bounds()],
                        Primitive::damage,
                    )
                    .into_iter()
                    .filter_map(|r| (r * *ta).expand(1.0).intersection(ba))
                    .collect()
                }
                _ => bounds(a).into_iter().chain(bounds(b)).collect(),
            },
        );

        let images = damage::diff(
            &previous.images,
            &current.images,
            |image| vec![image.bounds().expand(1.0)],
            image_damage,
        );

        damage.extend(text);
        damage.extend(primitives);
        damage.extend(images);
        damage
    }
}

fn image_damage(old: &Image, new: &Image) -> Vec<Rectangle> {
    if let (
        Image::Raster {
            image: a,
            bounds,
            clip_bounds,
        },
        Image::Raster {
            image: b,
            bounds: next,
            clip_bounds: clip,
        },
    ) = (old, new)
        && bounds == next
        && clip_bounds == clip
        && a.rotation == b.rotation
        && a.opacity == b.opacity
        && a.filter_method == b.filter_method
        && a.border_radius == b.border_radius
        && a.snap == b.snap
    {
        // Comparing cloned handles byte by byte scans the frozen desktop on
        // every toolbar hover. RGBA handles have unique, immutable IDs.
        if a.handle.id() == b.handle.id() {
            return vec![];
        }
        // Small icons use a wider resampling kernel.
        if a.rotation.0 == 0.
            && bounds.width.max(bounds.height) > 32.
            && let Some((size, before)) = rgba(&a.handle)
            && let Some((next_size, after)) = rgba(&b.handle)
            && size == next_size
        {
            return changed_tiles(*bounds, size, before, after);
        }
    }
    if old == new {
        vec![]
    } else {
        vec![old.bounds().expand(1.), new.bounds().expand(1.)]
    }
}

fn rgba(handle: &core::image::Handle) -> Option<(core::Size<usize>, &[u8])> {
    let core::image::Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return None;
    };
    let size = core::Size::new(*width as usize, *height as usize);
    let len = size.width.checked_mul(size.height)?.checked_mul(4)?;
    (len > 0 && len == pixels.len()).then_some((size, pixels))
}

// A new annotation preview can differ by just a few pixels. Compare with
// the frame actually in the buffer so skipped frames and undo erase old ink.
fn changed_tiles(
    bounds: Rectangle,
    size: core::Size<usize>,
    before: &[u8],
    after: &[u8],
) -> Vec<Rectangle> {
    const TILE: usize = 32;
    let (w, h) = (size.width, size.height);
    let cols = w.div_ceil(TILE);
    let mut changed = vec![false; cols * h.div_ceil(TILE)];
    let rows = before.chunks_exact(w * 4).zip(after.chunks_exact(w * 4));
    for (y, (a, b)) in rows.enumerate() {
        if a == b {
            continue;
        }
        for (x, (a, b)) in
            a.chunks(4 * TILE).zip(b.chunks(4 * TILE)).enumerate()
        {
            changed[y / TILE * cols + x] |= a != b;
        }
    }

    let sx = bounds.width / w as f32;
    let sy = bounds.height / h as f32;
    let mut dirty = vec![];
    // Join adjacent tiles before iced groups the damage. This keeps long
    // strokes from repeatedly expanding a rectangle across untouched pixels.
    for (row, tiles) in changed.chunks_exact(cols).enumerate() {
        let y = row * TILE;
        let mut right = 0;
        for run in tiles.chunk_by(|a, b| a == b) {
            let x = right;
            right = (x + run.len() * TILE).min(w);
            if !run[0] {
                continue;
            }
            // Include adjacent bilinear samples, even when zoomed.
            let strip = Rectangle {
                x: bounds.x + (x as f32 - 1.) * sx,
                y: bounds.y + (y as f32 - 1.) * sy,
                width: (right - x + 2) as f32 * sx,
                height: (TILE.min(h - y) + 2) as f32 * sy,
            };
            dirty.push(strip.expand(1.));
        }
    }
    dirty
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            bounds: Rectangle::INFINITE,
            quads: Vec::new(),
            primitives: Vec::new(),
            text: Vec::new(),
            images: Vec::new(),
        }
    }
}

impl graphics::Layer for Layer {
    fn with_bounds(bounds: Rectangle) -> Self {
        Self {
            bounds,
            ..Self::default()
        }
    }

    fn bounds(&self) -> Rectangle {
        self.bounds
    }

    fn flush(&mut self) {}

    fn resize(&mut self, bounds: Rectangle) {
        self.bounds = bounds;
    }

    fn reset(&mut self) {
        self.bounds = Rectangle::INFINITE;

        self.quads.clear();
        self.primitives.clear();
        self.text.clear();
        self.images.clear();
    }

    fn start(&self) -> usize {
        if !self.quads.is_empty() {
            return 1;
        }

        if !self.primitives.is_empty() {
            return 2;
        }

        if !self.images.is_empty() {
            return 3;
        }

        if !self.text.is_empty() {
            return 4;
        }

        usize::MAX
    }

    fn end(&self) -> usize {
        if !self.text.is_empty() {
            return 4;
        }

        if !self.images.is_empty() {
            return 3;
        }

        if !self.primitives.is_empty() {
            return 2;
        }

        if !self.quads.is_empty() {
            return 1;
        }

        0
    }

    fn merge(&mut self, layer: &mut Self) {
        self.quads.append(&mut layer.quads);
        self.primitives.append(&mut layer.primitives);
        self.text.append(&mut layer.text);
        self.images.append(&mut layer.images);
    }
}

#[derive(Debug, Clone)]
pub enum Item<T> {
    Live(T),
    Group(Vec<T>, Rectangle, Transformation),
    Cached(Arc<[T]>, Rectangle, Transformation),
}

impl<T> Item<T> {
    pub fn transformation(&self) -> Transformation {
        match self {
            Item::Live(_) => Transformation::IDENTITY,
            Item::Group(_, _, transformation)
            | Item::Cached(_, _, transformation) => *transformation,
        }
    }

    pub fn clip_bounds(&self) -> Rectangle {
        match self {
            Item::Live(_) => Rectangle::INFINITE,
            Item::Group(_, clip_bounds, _)
            | Item::Cached(_, clip_bounds, _) => *clip_bounds,
        }
    }

    pub fn as_slice(&self) -> &[T] {
        match self {
            Item::Live(item) => std::slice::from_ref(item),
            Item::Group(group, _, _) => group.as_slice(),
            Item::Cached(cache, _, _) => cache,
        }
    }
}
