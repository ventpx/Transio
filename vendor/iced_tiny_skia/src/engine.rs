use crate::Primitive;
use crate::clip::Clip;
use crate::core::renderer::Quad;
use crate::core::{
    Background, Color, Gradient, Rectangle, Transformation, Vector,
};
use crate::graphics::{Image, Text};
use crate::text;

#[derive(Debug)]
pub struct Engine {
    text_pipeline: text::Pipeline,

    #[cfg(feature = "image")]
    pub(crate) raster_pipeline: crate::raster::Pipeline,
    #[cfg(feature = "svg")]
    pub(crate) vector_pipeline: crate::vector::Pipeline,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            text_pipeline: text::Pipeline::new(),
            #[cfg(feature = "image")]
            raster_pipeline: crate::raster::Pipeline::new(),
            #[cfg(feature = "svg")]
            vector_pipeline: crate::vector::Pipeline::new(),
        }
    }

    pub fn draw_quad(
        &mut self,
        quad: &Quad,
        background: &Background,
        transformation: Transformation,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip: &mut Clip<'_>,
        clip_bounds: Rectangle,
    ) {
        if !valid_rect(quad.bounds) {
            return;
        }
        let physical_bounds = quad.bounds * transformation;

        let body_visible = clip_bounds.intersects(&physical_bounds);
        let shadow = shadow_bounds(quad).and_then(|bounds| {
            (bounds * transformation).intersection(&clip_bounds)
        });

        if !body_visible && shadow.is_none() {
            return;
        }

        let mut fill_border_radius = <[f32; 4]>::from(quad.border.radius);

        for radius in &mut fill_border_radius {
            *radius = radius
                .max(0.0)
                .min(quad.bounds.width / 2.0)
                .min(quad.bounds.height / 2.0);
        }

        // The shadow can intersect a damaged strip even when the body does not.
        if let Some(region) = shadow {
            let scale = transformation.scale_factor();
            let radii = fill_border_radius.map(|radius| radius * scale);
            let inset = radii.into_iter().fold(0.0, f32::max) + 1.0;
            // Only skip pixels safely inside an opaque fill. Leave all
            // antialiased edges and rounded corners for compositing.
            let interior =
                matches!(background, Background::Color(c) if c.a == 1.0)
                    .then(|| physical_bounds.shrink(inset))
                    .filter(|inner| valid_rect(*inner));
            if !interior.is_some_and(|inner| region.is_within(&inner)) {
                draw_shadow(
                    quad.shadow,
                    physical_bounds,
                    scale,
                    radii,
                    region,
                    pixels,
                    interior.and_then(Rectangle::snap),
                );
            }
        }

        if !body_visible {
            return;
        }

        // Masking a desktop-sized dimmer still blends the entire screen for
        // each dirty tile. Restrict a flat fill to the damaged interior.
        if let Background::Color(color) = background
            && quad.border.width == 0.
            && fill_border_radius == [0.; 4]
            && clip_bounds.is_within(&physical_bounds)
            && clip_bounds.snap().map(Rectangle::from) == Some(clip_bounds)
        {
            fill_rect(pixels, clip_bounds, into_color(*color), true);
            return;
        }
        let clip_mask = if physical_bounds.is_within(&clip_bounds) {
            None
        } else {
            clip.get(clip_bounds)
        };
        let transform = into_transform(transformation);
        let border_width = quad
            .border
            .width
            .min(quad.bounds.width / 2.0)
            .min(quad.bounds.height / 2.0);
        let Some(path) = rounded_rectangle(quad.bounds, fill_border_radius)
        else {
            return;
        };
        // The low-precision pipeline rounds coverage differently for masked
        // and unmasked edges. Keep full and partial paints pixel-identical.

        pixels.fill_path(
            &path,
            &tiny_skia::Paint {
                shader: match background {
                    Background::Color(color) => {
                        tiny_skia::Shader::SolidColor(into_color(*color))
                    }
                    Background::Gradient(Gradient::Linear(linear)) => {
                        let (start, end) =
                            linear.angle.to_distance(&quad.bounds);

                        let stops: Vec<tiny_skia::GradientStop> = linear
                            .stops
                            .into_iter()
                            .flatten()
                            .map(|stop| {
                                tiny_skia::GradientStop::new(
                                    stop.offset,
                                    into_color(stop.color),
                                )
                            })
                            .collect();

                        tiny_skia::LinearGradient::new(
                            tiny_skia::Point {
                                x: start.x,
                                y: start.y,
                            },
                            tiny_skia::Point { x: end.x, y: end.y },
                            if stops.is_empty() {
                                vec![tiny_skia::GradientStop::new(
                                    0.0,
                                    tiny_skia::Color::BLACK,
                                )]
                            } else {
                                stops
                            },
                            tiny_skia::SpreadMode::Pad,
                            tiny_skia::Transform::identity(),
                        )
                        .unwrap_or(
                            tiny_skia::Shader::SolidColor(
                                tiny_skia::Color::TRANSPARENT,
                            ),
                        )
                    }
                },
                anti_alias: true,
                force_hq_pipeline: true,
                ..tiny_skia::Paint::default()
            },
            tiny_skia::FillRule::EvenOdd,
            transform,
            clip_mask,
        );

        // Fill the ring directly in device space. A temporary logical-size
        // bitmap truncated subpixel borders and got scaled a second time.
        if border_width > 0.0 && quad.border.color.a > 0.0 {
            let mut ring = tiny_skia::PathBuilder::new();
            ring.push_path(&path);
            let inner = quad.bounds.shrink(border_width);
            if valid_rect(inner) {
                let radii =
                    fill_border_radius.map(|r| (r - border_width).max(0.0));
                if let Some(hole) = rounded_rectangle(inner, radii) {
                    ring.push_path(&hole);
                }
            }
            if let Some(ring) = ring.finish() {
                pixels.fill_path(
                    &ring,
                    &tiny_skia::Paint {
                        shader: tiny_skia::Shader::SolidColor(into_color(
                            quad.border.color,
                        )),
                        anti_alias: true,
                        force_hq_pipeline: true,
                        ..tiny_skia::Paint::default()
                    },
                    tiny_skia::FillRule::EvenOdd,
                    transform,
                    clip_mask,
                );
            }
        }
    }

    pub fn draw_text(
        &mut self,
        text: &Text,
        transformation: Transformation,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip: &mut Clip<'_>,
        clip_bounds: Rectangle,
    ) {
        match text {
            Text::Paragraph {
                paragraph,
                position,
                color,
                clip_bounds: local_clip_bounds,
                transformation: local_transformation,
            } => {
                let transformation = transformation * *local_transformation;
                let Some(clip_bounds) = clip_bounds
                    .intersection(&(*local_clip_bounds * transformation))
                else {
                    return;
                };

                let physical_bounds =
                    Rectangle::new(*position, paragraph.min_bounds)
                        * transformation;

                if !clip_bounds.intersects(&physical_bounds.expand(2.0)) {
                    return;
                }

                let clip_mask = clip.section(clip_bounds);

                self.text_pipeline.draw_paragraph(
                    paragraph,
                    *position,
                    *color,
                    pixels,
                    clip_mask,
                    transformation,
                );
            }
            Text::Editor {
                editor,
                position,
                color,
                clip_bounds: local_clip_bounds,
                transformation: local_transformation,
            } => {
                let transformation = transformation * *local_transformation;
                let Some(clip_bounds) = clip_bounds
                    .intersection(&(*local_clip_bounds * transformation))
                else {
                    return;
                };

                let physical_bounds =
                    Rectangle::new(*position, editor.bounds) * transformation;

                if !clip_bounds.intersects(&physical_bounds.expand(2.0)) {
                    return;
                }

                let clip_mask = clip.section(clip_bounds);

                self.text_pipeline.draw_editor(
                    editor,
                    *position,
                    *color,
                    pixels,
                    clip_mask,
                    transformation,
                );
            }
            Text::Cached {
                content,
                bounds,
                color,
                size,
                line_height,
                font,
                align_x,
                align_y,
                shaping,
                clip_bounds: local_clip_bounds,
            } => {
                let Some(clip_bounds) = clip_bounds
                    .intersection(&(*local_clip_bounds * transformation))
                else {
                    return;
                };
                let clip_mask = clip.section(clip_bounds);

                self.text_pipeline.draw_cached(
                    content,
                    *bounds,
                    *color,
                    *size,
                    *line_height,
                    *font,
                    *align_x,
                    *align_y,
                    *shaping,
                    pixels,
                    clip_mask,
                    transformation,
                );
            }
            Text::Raw {
                raw,
                transformation: local_transformation,
            } => {
                let Some(buffer) = raw.buffer.upgrade() else {
                    return;
                };

                let transformation = transformation * *local_transformation;
                let Some(clip_bounds) = clip_bounds
                    .intersection(&(raw.clip_bounds * transformation))
                else {
                    return;
                };
                let clip_mask = clip.section(clip_bounds);

                self.text_pipeline.draw_raw(
                    &buffer,
                    raw.position,
                    raw.color,
                    pixels,
                    clip_mask,
                    transformation,
                );
            }
        }
    }

    pub fn draw_primitive(
        &mut self,
        primitive: &Primitive,
        transformation: Transformation,
        pixels: &mut tiny_skia::PixmapMut<'_>,
        clip: &mut Clip<'_>,
        clip_bounds: Rectangle,
    ) {
        let physical_bounds = primitive.visible_bounds() * transformation;
        if !clip_bounds.intersects(&physical_bounds) {
            return;
        }
        match primitive {
            Primitive::SolidRect(_, color) => {
                if let Some(area) = physical_bounds.intersection(&clip_bounds) {
                    fill_rect(pixels, area, *color, false);
                }
            }
            Primitive::Fill { path, paint, rule } => {
                pixels.fill_path(
                    path,
                    paint,
                    *rule,
                    into_transform(transformation),
                    clip.get(clip_bounds),
                );
            }
            Primitive::Stroke {
                path,
                paint,
                stroke,
            } => {
                pixels.stroke_path(
                    path,
                    paint,
                    stroke,
                    into_transform(transformation),
                    clip.get(clip_bounds),
                );
            }
        }
    }

    #[cfg(feature = "image")]
    pub(crate) fn image_covers(
        &mut self,
        item: &Image,
        damage: Rectangle,
        scale: f32,
    ) -> bool {
        let Image::Raster {
            image,
            bounds,
            clip_bounds,
        } = item
        else {
            return false;
        };
        image.opacity == 1.
            && image.rotation.0 == 0.
            && bounds.width.max(bounds.height) > 32.
            && valid_rect(*bounds * scale)
            && damage.is_within(&(*bounds * scale))
            && damage.is_within(&(*clip_bounds * scale))
            && self
                .raster_pipeline
                .opaque_source(&image.handle)
                .is_some_and(|s| s.width().max(s.height()) > 96)
    }

    pub fn draw_image(
        &mut self,
        image: &Image,
        _transformation: Transformation,
        _pixels: &mut tiny_skia::PixmapMut<'_>,
        _clip: &mut Clip<'_>,
        _clip_bounds: Rectangle,
    ) {
        match image {
            #[cfg(feature = "image")]
            Image::Raster {
                image,
                bounds,
                clip_bounds,
            } => {
                let Some(visible) = _clip_bounds
                    .intersection(&(*clip_bounds * _transformation))
                else {
                    return;
                };
                let physical_bounds = *bounds * _transformation;
                if !valid_rect(physical_bounds)
                    || !visible.intersects(
                        &physical_bounds.rotate(image.rotation).expand(1.0),
                    )
                {
                    return;
                }
                let center = physical_bounds.center();
                let radians = f32::from(image.rotation);

                let transform = into_transform(_transformation).post_rotate_at(
                    radians.to_degrees(),
                    center.x,
                    center.y,
                );

                self.raster_pipeline.draw(
                    &image.handle,
                    image.filter_method,
                    *bounds,
                    image.opacity,
                    _pixels,
                    transform,
                    Some((_clip, visible)),
                );
            }
            #[cfg(feature = "svg")]
            Image::Vector {
                svg,
                bounds,
                clip_bounds,
            } => {
                let Some(visible) = _clip_bounds
                    .intersection(&(*clip_bounds * _transformation))
                else {
                    return;
                };
                let physical_bounds = *bounds * _transformation;
                if !valid_rect(physical_bounds)
                    || !visible.intersects(
                        &physical_bounds.rotate(svg.rotation).expand(1.0),
                    )
                {
                    return;
                }
                let clip_mask = _clip.get(visible);

                let center = physical_bounds.center();
                let radians = f32::from(svg.rotation);

                let transform = into_transform(_transformation).post_rotate_at(
                    radians.to_degrees(),
                    center.x,
                    center.y,
                );

                self.vector_pipeline.draw(
                    &svg.handle,
                    svg.color,
                    *bounds,
                    svg.opacity,
                    _pixels,
                    transform,
                    clip_mask,
                );
            }
            #[cfg(not(feature = "image"))]
            Image::Raster { .. } => {
                log::warn!(
                    "Unsupported primitive in `iced_tiny_skia`: {image:?}",
                );
            }
            #[cfg(not(feature = "svg"))]
            Image::Vector { .. } => {
                log::warn!(
                    "Unsupported primitive in `iced_tiny_skia`: {image:?}",
                );
            }
        }
    }

    pub fn trim(&mut self) {
        self.text_pipeline.trim_cache();

        #[cfg(feature = "image")]
        self.raster_pipeline.trim_cache();

        #[cfg(feature = "svg")]
        self.vector_pipeline.trim_cache();
    }
}

fn fill_rect(
    pixels: &mut tiny_skia::PixmapMut<'_>,
    r: Rectangle,
    color: tiny_skia::Color,
    force_hq_pipeline: bool,
) {
    // Snap endpoints together so adjacent dimmed strips meet exactly.
    if let Some(r) = r.snap()
        && let Some(rect) = tiny_skia::Rect::from_xywh(
            r.x as f32,
            r.y as f32,
            r.width as f32,
            r.height as f32,
        )
    {
        pixels.fill_rect(
            rect,
            &tiny_skia::Paint {
                shader: tiny_skia::Shader::SolidColor(color),
                anti_alias: false,
                force_hq_pipeline,
                ..Default::default()
            },
            tiny_skia::Transform::identity(),
            None,
        );
    }
}

pub fn into_color(color: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba(color.b, color.g, color.r, color.a)
        .unwrap_or(tiny_skia::Color::TRANSPARENT)
}

fn into_transform(transformation: Transformation) -> tiny_skia::Transform {
    let translation = transformation.translation();

    tiny_skia::Transform {
        sx: transformation.scale_factor(),
        kx: 0.0,
        ky: 0.0,
        sy: transformation.scale_factor(),
        tx: translation.x,
        ty: translation.y,
    }
}

fn valid_rect(rect: Rectangle) -> bool {
    rect.width > 0.
        && rect.height > 0.
        && (rect.x + rect.width).is_finite()
        && (rect.y + rect.height).is_finite()
}

fn rounded_rectangle(
    bounds: Rectangle,
    border_radius: [f32; 4],
) -> Option<tiny_skia::Path> {
    let [top_left, top_right, bottom_right, bottom_left] = border_radius;

    if top_left == 0.0
        && top_right == 0.0
        && bottom_right == 0.0
        && bottom_left == 0.0
    {
        return tiny_skia::Rect::from_xywh(
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
        )
        .map(tiny_skia::PathBuilder::from_rect);
    }

    if top_left == top_right
        && top_left == bottom_right
        && top_left == bottom_left
        && top_left == bounds.width / 2.0
        && top_left == bounds.height / 2.0
    {
        return tiny_skia::PathBuilder::from_circle(
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
            top_left,
        );
    }

    let mut builder = tiny_skia::PathBuilder::new();

    builder.move_to(bounds.x + top_left, bounds.y);
    builder.line_to(bounds.x + bounds.width - top_right, bounds.y);

    if top_right > 0.0 {
        arc_to(
            &mut builder,
            bounds.x + bounds.width - top_right,
            bounds.y,
            bounds.x + bounds.width,
            bounds.y + top_right,
            top_right,
        );
    }

    maybe_line_to(
        &mut builder,
        bounds.x + bounds.width,
        bounds.y + bounds.height - bottom_right,
    );

    if bottom_right > 0.0 {
        arc_to(
            &mut builder,
            bounds.x + bounds.width,
            bounds.y + bounds.height - bottom_right,
            bounds.x + bounds.width - bottom_right,
            bounds.y + bounds.height,
            bottom_right,
        );
    }

    maybe_line_to(
        &mut builder,
        bounds.x + bottom_left,
        bounds.y + bounds.height,
    );

    if bottom_left > 0.0 {
        arc_to(
            &mut builder,
            bounds.x + bottom_left,
            bounds.y + bounds.height,
            bounds.x,
            bounds.y + bounds.height - bottom_left,
            bottom_left,
        );
    }

    maybe_line_to(&mut builder, bounds.x, bounds.y + top_left);

    if top_left > 0.0 {
        arc_to(
            &mut builder,
            bounds.x,
            bounds.y + top_left,
            bounds.x + top_left,
            bounds.y,
            top_left,
        );
    }

    builder.close();
    builder.finish()
}

fn maybe_line_to(path: &mut tiny_skia::PathBuilder, x: f32, y: f32) {
    if path.last_point() != Some(tiny_skia::Point { x, y }) {
        path.line_to(x, y);
    }
}

fn arc_to(
    path: &mut tiny_skia::PathBuilder,
    x_from: f32,
    y_from: f32,
    x_to: f32,
    y_to: f32,
    radius: f32,
) {
    let svg_arc = kurbo::SvgArc {
        from: kurbo::Point::new(f64::from(x_from), f64::from(y_from)),
        to: kurbo::Point::new(f64::from(x_to), f64::from(y_to)),
        radii: kurbo::Vec2::new(f64::from(radius), f64::from(radius)),
        x_rotation: 0.0,
        large_arc: false,
        sweep: true,
    };

    match kurbo::Arc::from_svg_arc(&svg_arc) {
        Some(arc) => {
            arc.to_cubic_beziers(0.1, |p1, p2, p| {
                path.cubic_to(
                    p1.x as f32,
                    p1.y as f32,
                    p2.x as f32,
                    p2.y as f32,
                    p.x as f32,
                    p.y as f32,
                );
            });
        }
        None => {
            path.line_to(x_to, y_to);
        }
    }
}

/// Logical extent shared by invalidation and rasterization.
pub(crate) fn shadow_bounds(quad: &Quad) -> Option<Rectangle> {
    let shadow = quad.shadow;
    (shadow.color.a > 0.0).then(|| {
        (quad.bounds + shadow.offset).expand(shadow.blur_radius.max(0.0))
    })
}

fn draw_shadow(
    shadow: crate::core::Shadow,
    body: Rectangle,
    scale: f32,
    radii: [f32; 4],
    region: Rectangle,
    pixels: &mut tiny_skia::PixmapMut<'_>,
    interior: Option<Rectangle<u32>>,
) {
    let Some(half) =
        tiny_skia::Size::from_wh(body.width / 2., body.height / 2.)
    else {
        return;
    };
    let Some(visible) = region.snap() else {
        return;
    };
    let x = visible.x;
    let y = visible.y;
    let right = (x + visible.width).min(pixels.width());
    let bottom = (y + visible.height).min(pixels.height());
    if x >= right || y >= bottom {
        return;
    }

    // Blend directly into the clipped rows. No temporary shadow pixmap or
    // full-size mask is needed, even for large translucent panels.
    let center = body.center() + shadow.offset * scale;
    let blur = shadow.blur_radius * scale;
    let color = into_color(shadow.color);
    let stride = pixels.width() as usize;
    // Across a toolbar's straight edge the signed distance only varies by row.
    let straight = if radii == [radii[0]; 4] {
        half.width() - radii[0]
    } else {
        -1.
    };
    for row in y..bottom {
        let base = row as usize * stride;
        let line =
            &mut pixels.pixels_mut()[base + x as usize..base + right as usize];
        let hidden = interior.filter(|r| row >= r.y && row < r.y + r.height);
        let mut middle = None;
        for (column, pixel) in line.iter_mut().enumerate() {
            let px = x + column as u32;
            if hidden.is_some_and(|r| px >= r.x && px < r.x + r.width) {
                continue;
            }
            let dx = px as f32 + 0.5 - center.x;
            if dx.abs() <= straight
                && let Some(sample) = middle
            {
                source_over(pixel, sample);
                continue;
            }
            let distance = rounded_box_sdf(
                Vector::new(dx, row as f32 + 0.5 - center.y),
                half,
                &radii,
            );
            let opacity = if blur > 0.0 {
                1.0 - smoothstep(-blur, blur, distance.max(0.0))
            } else if distance <= 0.0 {
                1.0
            } else {
                continue;
            };
            let mut sample = color;
            sample.apply_opacity(opacity);
            let sample = sample.to_color_u8().premultiply();
            if dx.abs() <= straight {
                middle = Some(sample);
            }
            source_over(pixel, sample);
        }
    }
}

fn source_over(
    dst: &mut tiny_skia::PremultipliedColorU8,
    src: tiny_skia::PremultipliedColorU8,
) {
    let inverse = u16::from(255 - src.alpha());
    let blend = |s: u8, d: u8| s + ((u16::from(d) * inverse + 127) / 255) as u8;
    *dst = tiny_skia::PremultipliedColorU8::from_rgba(
        blend(src.red(), dst.red()),
        blend(src.green(), dst.green()),
        blend(src.blue(), dst.blue()),
        blend(src.alpha(), dst.alpha()),
    )
    .unwrap_or(*dst);
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let x = ((x - a) / (b - a)).clamp(0.0, 1.0);

    x * x * (3.0 - 2.0 * x)
}

fn rounded_box_sdf(
    to_center: Vector,
    size: tiny_skia::Size,
    radii: &[f32],
) -> f32 {
    let radius = match (to_center.x > 0.0, to_center.y > 0.0) {
        (true, true) => radii[2],
        (true, false) => radii[1],
        (false, true) => radii[3],
        (false, false) => radii[0],
    };

    let x = (to_center.x.abs() - size.width() + radius).max(0.0);
    let y = (to_center.y.abs() - size.height() + radius).max(0.0);

    (x * x + y * y).sqrt() - radius
}
