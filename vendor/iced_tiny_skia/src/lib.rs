#![allow(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
pub mod window;

mod clip;
mod coverage;
mod engine;
mod layer;
mod primitive;
mod settings;
mod text;

#[cfg(feature = "image")]
mod raster;

#[cfg(feature = "svg")]
mod vector;

#[cfg(feature = "geometry")]
pub mod geometry;

use iced_debug as debug;
pub use iced_graphics as graphics;
pub use iced_graphics::core;

pub use layer::Layer;
pub use primitive::Primitive;
pub use settings::Settings;

#[cfg(feature = "geometry")]
pub use geometry::Geometry;

use crate::core::renderer;
use crate::core::{
    Background, Color, Font, Pixels, Point, Rectangle, Size, Transformation,
};
use crate::engine::Engine;
use crate::graphics::Viewport;
use crate::graphics::compositor;
use crate::graphics::text::{Editor, Paragraph};

/// A [`tiny-skia`] graphics renderer for [`iced`].
///
/// [`tiny-skia`]: https://github.com/RazrFalcon/tiny-skia
/// [`iced`]: https://github.com/iced-rs/iced
#[derive(Debug)]
pub struct Renderer {
    default_font: Font,
    default_text_size: Pixels,
    layers: layer::Stack,
    engine: Engine, // TODO: Shared engine
}

impl Renderer {
    pub fn new(default_font: Font, default_text_size: Pixels) -> Self {
        Self {
            default_font,
            default_text_size,
            layers: layer::Stack::new(),
            engine: Engine::new(),
        }
    }

    pub fn layers(&mut self) -> &[Layer] {
        self.layers.flush();
        self.layers.as_slice()
    }

    pub fn draw(
        &mut self,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip_mask: &mut tiny_skia::Mask,
        viewport: &Viewport,
        damage: &[Rectangle],
        background_color: Color,
    ) {
        let scale_factor = viewport.scale_factor();
        if !scale_factor.is_finite() || scale_factor <= 0.0 {
            return;
        }
        if clip_mask.width() != pixels.width()
            || clip_mask.height() != pixels.height()
        {
            let Some(mask) =
                tiny_skia::Mask::new(pixels.width(), pixels.height())
            else {
                return;
            };
            *clip_mask = mask;
        }

        self.layers.flush();

        let canvas = Rectangle::with_size(Size::new(
            pixels.width() as f32,
            pixels.height() as f32,
        ));
        let mut clip = clip::Clip::new(clip_mask);
        let background = engine::into_color(background_color)
            .to_color_u8()
            .premultiply();

        for &bounds in damage {
            let Some(damage_bounds) =
                clip::damage(bounds * scale_factor, canvas)
            else {
                continue;
            };

            let stride = pixels.width() as usize;
            let x = damage_bounds.x as usize;
            let y = damage_bounds.y as usize;
            for row in y..y + damage_bounds.height as usize {
                let start = row * stride + x;
                pixels.pixels_mut()
                    [start..start + damage_bounds.width as usize]
                    .fill(background);
            }

            // An opaque annotation preview hides the desktop and dimmer below
            // it. Only skip layers when the entire damaged rectangle is covered.
            let layers = self.layers.as_slice();
            #[cfg(feature = "image")]
            let layers = {
                let first = layers.iter().rposition(|layer| {
                    damage_bounds.is_within(&(layer.bounds * scale_factor))
                        && layer.images.iter().any(|image| {
                            self.engine.image_covers(
                                image,
                                damage_bounds,
                                scale_factor,
                            )
                        })
                });
                &layers[first.unwrap_or(0)..]
            };
            for layer in layers {
                let Some(layer_bounds) =
                    damage_bounds.intersection(&(layer.bounds * scale_factor))
                else {
                    continue;
                };

                if !layer.quads.is_empty() {
                    let render_span = debug::render(debug::Primitive::Quad);
                    for (quad, background) in &layer.quads {
                        self.engine.draw_quad(
                            quad,
                            background,
                            Transformation::scale(scale_factor),
                            pixels,
                            &mut clip,
                            layer_bounds,
                        );
                    }
                    render_span.finish();
                }

                if !layer.primitives.is_empty() {
                    let render_span = debug::render(debug::Primitive::Triangle);

                    for group in &layer.primitives {
                        let Some(group_bounds) = (group.clip_bounds()
                            * scale_factor)
                            .intersection(&layer_bounds)
                        else {
                            continue;
                        };

                        for primitive in group.as_slice() {
                            self.engine.draw_primitive(
                                primitive,
                                Transformation::scale(scale_factor)
                                    * group.transformation(),
                                pixels,
                                &mut clip,
                                group_bounds,
                            );
                        }
                    }

                    render_span.finish();
                }

                if !layer.images.is_empty() {
                    let render_span = debug::render(debug::Primitive::Image);

                    for image in &layer.images {
                        self.engine.draw_image(
                            image,
                            Transformation::scale(scale_factor),
                            pixels,
                            &mut clip,
                            layer_bounds,
                        );
                    }

                    render_span.finish();
                }

                if !layer.text.is_empty() {
                    let render_span = debug::render(debug::Primitive::Image);

                    for group in &layer.text {
                        let Some(group_bounds) = (group.clip_bounds()
                            * scale_factor)
                            .intersection(&layer_bounds)
                        else {
                            continue;
                        };
                        for text in group.as_slice() {
                            self.engine.draw_text(
                                text,
                                Transformation::scale(scale_factor)
                                    * group.transformation(),
                                pixels,
                                &mut clip,
                                group_bounds,
                            );
                        }
                    }

                    render_span.finish();
                }
            }
        }

        self.engine.trim();
    }
}

impl core::Renderer for Renderer {
    fn start_layer(&mut self, bounds: Rectangle) {
        self.layers.push_clip(bounds);
    }

    fn end_layer(&mut self) {
        self.layers.pop_clip();
    }

    fn start_transformation(&mut self, transformation: Transformation) {
        self.layers.push_transformation(transformation);
    }

    fn end_transformation(&mut self) {
        self.layers.pop_transformation();
    }

    fn fill_quad(
        &mut self,
        quad: renderer::Quad,
        background: impl Into<Background>,
    ) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_quad(quad, background.into(), transformation);
    }

    fn reset(&mut self, new_bounds: Rectangle) {
        self.layers.reset(new_bounds);
    }

    fn allocate_image(
        &mut self,
        _handle: &core::image::Handle,
        callback: impl FnOnce(Result<core::image::Allocation, core::image::Error>)
        + Send
        + 'static,
    ) {
        #[cfg(feature = "image")]
        #[allow(unsafe_code)]
        // TODO: Concurrency
        callback(self.engine.raster_pipeline.load(_handle));

        #[cfg(not(feature = "image"))]
        callback(Err(core::image::Error::Unsupported));
    }
}

impl core::text::Renderer for Renderer {
    type Font = Font;
    type Paragraph = Paragraph;
    type Editor = Editor;

    const ICON_FONT: Font = Font::with_name("Iced-Icons");
    const CHECKMARK_ICON: char = '\u{f00c}';
    const ARROW_DOWN_ICON: char = '\u{e800}';
    const ICED_LOGO: char = '\u{e801}';
    const SCROLL_UP_ICON: char = '\u{e802}';
    const SCROLL_DOWN_ICON: char = '\u{e803}';
    const SCROLL_LEFT_ICON: char = '\u{e804}';
    const SCROLL_RIGHT_ICON: char = '\u{e805}';

    fn default_font(&self) -> Self::Font {
        self.default_font
    }

    fn default_size(&self) -> Pixels {
        self.default_text_size
    }

    fn fill_paragraph(
        &mut self,
        text: &Self::Paragraph,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
    ) {
        let (layer, transformation) = self.layers.current_mut();

        layer.draw_paragraph(
            text,
            position,
            color,
            clip_bounds,
            transformation,
        );
    }

    fn fill_editor(
        &mut self,
        editor: &Self::Editor,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
    ) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_editor(editor, position, color, clip_bounds, transformation);
    }

    fn fill_text(
        &mut self,
        text: core::Text,
        position: Point,
        color: Color,
        clip_bounds: Rectangle,
    ) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_text(text, position, color, clip_bounds, transformation);
    }
}

impl graphics::text::Renderer for Renderer {
    fn fill_raw(&mut self, raw: graphics::text::Raw) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_text_raw(raw, transformation);
    }
}

#[cfg(feature = "geometry")]
impl graphics::geometry::Renderer for Renderer {
    type Geometry = Geometry;
    type Frame = geometry::Frame;

    fn new_frame(&self, bounds: Rectangle) -> Self::Frame {
        geometry::Frame::new(bounds)
    }

    fn draw_geometry(&mut self, geometry: Self::Geometry) {
        let (layer, transformation) = self.layers.current_mut();

        match geometry {
            Geometry::Live {
                primitives,
                images,
                text,
                clip_bounds,
            } => {
                layer.draw_primitive_group(
                    primitives,
                    clip_bounds,
                    transformation,
                );

                for image in images {
                    layer.draw_image(image, transformation);
                }

                layer.draw_text_group(text, clip_bounds, transformation);
            }
            Geometry::Cache(cache) => {
                layer.draw_primitive_cache(
                    cache.primitives,
                    cache.clip_bounds,
                    transformation,
                );

                for image in cache.images.iter() {
                    layer.draw_image(image.clone(), transformation);
                }

                layer.draw_text_cache(
                    cache.text,
                    cache.clip_bounds,
                    transformation,
                );
            }
        }
    }
}

impl graphics::mesh::Renderer for Renderer {
    fn draw_mesh(&mut self, _mesh: graphics::Mesh) {
        log::warn!("iced_tiny_skia does not support drawing meshes");
    }

    fn draw_mesh_cache(&mut self, _cache: iced_graphics::mesh::Cache) {
        log::warn!("iced_tiny_skia does not support drawing meshes");
    }
}

#[cfg(feature = "image")]
impl core::image::Renderer for Renderer {
    type Handle = core::image::Handle;

    fn load_image(
        &self,
        handle: &Self::Handle,
    ) -> Result<core::image::Allocation, core::image::Error> {
        self.engine.raster_pipeline.load(handle)
    }

    fn measure_image(
        &self,
        handle: &Self::Handle,
    ) -> Option<crate::core::Size<u32>> {
        self.engine.raster_pipeline.dimensions(handle)
    }

    fn draw_image(
        &mut self,
        image: core::Image,
        bounds: Rectangle,
        clip_bounds: Rectangle,
    ) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_raster(image, bounds, clip_bounds, transformation);
    }
}

#[cfg(feature = "svg")]
impl core::svg::Renderer for Renderer {
    fn measure_svg(
        &self,
        handle: &core::svg::Handle,
    ) -> crate::core::Size<u32> {
        self.engine.vector_pipeline.viewport_dimensions(handle)
    }

    fn draw_svg(
        &mut self,
        svg: core::Svg,
        bounds: Rectangle,
        clip_bounds: Rectangle,
    ) {
        let (layer, transformation) = self.layers.current_mut();
        layer.draw_svg(svg, bounds, clip_bounds, transformation);
    }
}

impl compositor::Default for Renderer {
    type Compositor = window::Compositor;
}

impl renderer::Headless for Renderer {
    async fn new(
        default_font: Font,
        default_text_size: Pixels,
        backend: Option<&str>,
    ) -> Option<Self> {
        if backend.is_some_and(|backend| {
            !["tiny-skia", "tiny_skia"].contains(&backend)
        }) {
            return None;
        }

        Some(Self::new(default_font, default_text_size))
    }

    fn name(&self) -> String {
        "tiny-skia".to_owned()
    }

    fn screenshot(
        &mut self,
        size: Size<u32>,
        scale_factor: f32,
        background_color: Color,
    ) -> Vec<u8> {
        let viewport = Viewport::with_physical_size(size, scale_factor);

        window::compositor::screenshot(self, &viewport, background_color)
    }
}

#[cfg(test)]
mod repaint_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Border, Renderer as _, Shadow, Vector};

    fn menu() -> renderer::Quad {
        renderer::Quad {
            bounds: Rectangle {
                x: 8.,
                y: 12.,
                width: 64.,
                height: 54.,
            },
            border: Border::default().rounded(9),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.13),
                offset: Vector::new(0., 3.),
                blur_radius: 10.,
            },
            ..Default::default()
        }
    }

    #[test]
    fn fractional_drag_only_repaints_the_changed_strip() {
        let viewport = Viewport::with_physical_size(Size::new(320, 240), 2.);
        let full = Rectangle::with_size(viewport.logical_size());
        let mut mask = tiny_skia::Mask::new(320, 240).unwrap();
        let mut pixels = tiny_skia::Pixmap::new(320, 240).unwrap();
        let mut renderer = Renderer::new(Font::DEFAULT, Pixels(14.));
        let mut last = Layer::default();
        for x in [74.12, 75.36, 75.36, 69.81] {
            renderer.reset(full);
            let (layer, transform) = renderer.layers.current_mut();
            layer.draw_primitive_group(
                vec![Primitive::SolidRect(
                    Rectangle {
                        x,
                        width: full.width - x,
                        ..full
                    },
                    engine::into_color(Color::BLACK.scale_alpha(0.48)),
                )],
                full,
                transform,
            );
            let damage = Layer::damage(&last, layer);
            if last.bounds == full {
                assert!(damage.iter().all(|r| r.width < 9.0));
            }
            last = layer.clone();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &damage,
                Color::WHITE,
            );
            let mut fresh = tiny_skia::Pixmap::new(320, 240).unwrap();
            renderer.draw(
                &mut fresh.as_mut(),
                &mut mask,
                &viewport,
                &[full],
                Color::WHITE,
            );
            assert_eq!(pixels, fresh);
        }
    }

    #[test]
    fn partial_menu_repaints_match_a_clean_frame() {
        check_repaints(menu(), Color::WHITE);
    }

    #[test]
    fn translucent_capture_toolbar_does_not_darken_on_hover() {
        let mut toolbar = menu();
        toolbar.shadow.color = Color::BLACK.scale_alpha(0.24);
        toolbar.shadow.blur_radius = 12.;
        toolbar.border = Border::default()
            .rounded(12)
            .width(1)
            .color(Color::BLACK.scale_alpha(0.16));
        for color in [
            Color::from_rgb8(250, 250, 252),
            Color::from_rgb8(54, 54, 57),
        ] {
            check_repaints(toolbar, color.scale_alpha(0.94));
        }
    }

    fn check_repaints(quad: renderer::Quad, background: Color) {
        for scale in [1., 1.25, 1.5, 2.] {
            let side = (80. * scale) as u32;
            let viewport =
                Viewport::with_physical_size(Size::new(side, side), scale);
            let mut pixels = tiny_skia::Pixmap::new(side, side).unwrap();
            let mut mask = tiny_skia::Mask::new(side, side).unwrap();
            let mut renderer = Renderer::new(Font::DEFAULT, Pixels(14.));
            let full = Rectangle::with_size(viewport.logical_size());
            renderer.reset(full);
            renderer.fill_quad(quad, background);
            let mut draw = |pixels: &mut tiny_skia::Pixmap, area| {
                renderer.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &[area],
                    Color::WHITE,
                );
            };
            draw(&mut pixels, full);
            let clean = pixels.clone();
            assert!(
                clean.pixel(side / 2, (68. * scale) as u32).unwrap().red()
                    < 255
            );
            for y in [22.5, 38., 48.25, 22.5] {
                draw(
                    &mut pixels,
                    Rectangle {
                        x: 7.,
                        y,
                        width: 66.,
                        height: 14.,
                    },
                );
            }
            assert_eq!(pixels, clean, "hover at {scale}");
            draw(
                &mut pixels,
                Rectangle {
                    x: 25.,
                    y: 67.,
                    width: 12.,
                    height: 8.,
                },
            );
            assert_eq!(pixels, clean, "shadow alone at {scale}");
        }
    }

    #[test]
    fn closing_menu_invalidates_the_offset_blur() {
        let mut layer = Layer::default();
        layer.draw_quad(menu(), Color::WHITE.into(), Transformation::IDENTITY);
        let damage = Layer::damage(&layer, &Layer::default());
        assert!(damage.iter().any(|r| r.contains(Point::new(32., 76.))));
    }
}
