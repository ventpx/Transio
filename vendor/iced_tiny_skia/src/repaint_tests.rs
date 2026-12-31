//! Exercise the compositor's partial redraw path against a clean frame.
use crate::core::{
    Border, Color, Font, Pixels, Rectangle, Renderer as _, Shadow, Size,
    Vector, renderer::Quad,
};
use crate::{Layer, Renderer, graphics::Viewport};

const CANVAS: Rectangle = Rectangle {
    x: 0.,
    y: 0.,
    width: 128.,
    height: 96.,
};

fn menu(x: f32) -> Quad {
    Quad {
        bounds: Rectangle {
            x,
            y: 12.,
            width: 72.,
            height: 64.,
        },
        border: Border::default().rounded(8.),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.13),
            offset: Vector::new(-2., 3.),
            blur_radius: 10.,
        },
        ..Default::default()
    }
}

fn scene(menu: Option<Quad>, row: f32) -> Renderer {
    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    renderer.reset(CANVAS);
    if let Some(quad) = menu {
        renderer.fill_quad(quad, Color::WHITE);
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: quad.bounds.x + 4.,
                    y: row,
                    width: 64.,
                    height: 12.,
                },
                ..Default::default()
            },
            Color::from_rgb8(220, 228, 240),
        );
    }
    renderer
}

fn paint(
    renderer: &mut Renderer,
    scale: f32,
    pixels: &mut tiny_skia::Pixmap,
    damage: &[Rectangle],
) {
    let size = Size::new(pixels.width(), pixels.height());
    renderer.draw(
        &mut pixels.as_mut(),
        &mut tiny_skia::Mask::new(size.width, size.height).unwrap(),
        &Viewport::with_physical_size(size, scale),
        damage,
        Color::WHITE,
    );
}

fn check(
    scale: f32,
    mut old: Renderer,
    mut new: Renderer,
    damage: Option<Rectangle>,
) {
    let mut actual =
        tiny_skia::Pixmap::new((128. * scale) as u32, (96. * scale) as u32)
            .unwrap();
    let mut expected = actual.clone();
    paint(&mut old, scale, &mut actual, &[CANVAS]);
    let damage = damage.map_or_else(
        || {
            crate::graphics::damage::group(
                Layer::damage(&old.layers()[0], &new.layers()[0]),
                CANVAS,
            )
        },
        |rect| vec![rect],
    );
    paint(&mut new, scale, &mut expected, &[CANVAS]);
    for _ in 0..4 {
        paint(&mut new, scale, &mut actual, &damage);
    }
    let mismatch = actual
        .pixels()
        .iter()
        .zip(expected.pixels())
        .position(|(a, b)| a != b);
    assert_eq!(mismatch, None, "scale {scale}, damage {damage:?}");
}

#[test]
fn hover_repaints_match_a_clean_frame() {
    for scale in [1., 1.25, 1.5, 2.] {
        for x in [4., 32.] {
            check(
                scale,
                scene(Some(menu(x)), 16.),
                scene(Some(menu(x)), 48.),
                None,
            );
        }
    }
}

#[test]
fn shadow_only_damage_is_restored() {
    let strip = Rectangle {
        x: 24.,
        y: 20.,
        width: 4.,
        height: 16.,
    };
    check(
        1.5,
        scene(Some(menu(32.)), 16.),
        scene(Some(menu(32.)), 16.),
        Some(strip),
    );
}

#[test]
fn moving_or_closing_a_menu_clears_its_shadow() {
    for next in [Some(menu(44.)), None] {
        check(1.25, scene(Some(menu(16.)), 16.), scene(next, 16.), None);
    }
}

#[test]
fn layer_clip_preserves_only_the_visible_shadow() {
    let mut renderer = scene(None, 0.);
    renderer.start_layer(Rectangle {
        x: 28.,
        y: 0.,
        width: 90.,
        height: 96.,
    });
    renderer.fill_quad(menu(32.), Color::WHITE);
    renderer.end_layer();
    let mut pixels = tiny_skia::Pixmap::new(128, 96).unwrap();
    paint(&mut renderer, 1., &mut pixels, &[CANVAS]);
    let red = |x| pixels.pixel(x, 40).unwrap().red();
    assert_eq!(red(27), 255, "shadow outside the layer");
    assert!(red(28) < 255, "visible shadow was dropped");
    assert_eq!(red(32), 255, "opaque body must cover the shadow");
}

#[cfg(feature = "image")]
#[test]
fn repeated_invalid_images_do_not_poison_the_cache() {
    use crate::core::image::{Handle, Renderer as _};
    let renderer = scene(None, 0.);
    let handle = Handle::from_bytes(vec![0, 1, 2]);
    for _ in 0..3 {
        assert!(renderer.measure_image(&handle).is_none());
        assert!(renderer.load_image(&handle).is_err());
    }
}

#[cfg(feature = "image")]
fn picture(bounds: Rectangle, clip: Rectangle) -> Renderer {
    use crate::core::image::{Handle, Image, Renderer as _};
    let mut renderer = scene(None, 0.);
    let handle = Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
    renderer.draw_image(Image::new(handle), bounds, clip);
    renderer
}

#[cfg(feature = "image")]
#[test]
fn scaled_image_keeps_its_origin_and_local_clip() {
    let bounds = Rectangle {
        x: 17.,
        y: 13.,
        width: 64.,
        height: 56.,
    };
    let clip = Rectangle {
        x: 21.,
        y: 15.,
        width: 60.,
        height: 54.,
    };
    let mut pixels = tiny_skia::Pixmap::new(128, 96).unwrap();
    paint(&mut picture(bounds, clip), 1., &mut pixels, &[CANVAS]);
    let value = |x, y| pixels.pixel(x, y).unwrap().red();
    assert_eq!(value(20, 16), 255);
    assert_eq!(value(21, 15), 0);
    assert_eq!(value(80, 68), 0);
    assert_eq!(value(81, 68), 255);
}

#[test]
fn tiny_rounded_borders_do_not_require_a_whole_logical_pixel() {
    let mut renderer = scene(None, 0.);
    renderer.fill_quad(
        Quad {
            bounds: Rectangle {
                x: 12.,
                y: 16.,
                width: 0.75,
                height: 18.,
            },
            border: Border::default()
                .rounded(0.1)
                .width(0.3)
                .color(Color::BLACK),
            ..Default::default()
        },
        Color::WHITE,
    );
    let mut pixels = tiny_skia::Pixmap::new(256, 192).unwrap();
    paint(&mut renderer, 2., &mut pixels, &[CANVAS]);
    assert!(pixels.pixel(24, 40).unwrap().red() < 255);
}

#[test]
fn cached_text_respects_its_local_clip() {
    use crate::core::{Point, Text, text::Renderer as _};
    let mut renderer = scene(None, 0.);
    renderer.fill_text(
        Text {
            content: "MMMMMMMM".to_owned(),
            bounds: CANVAS.size(),
            size: Pixels(16.),
            font: Font::default(),
            line_height: Default::default(),
            align_x: Default::default(),
            align_y: crate::core::alignment::Vertical::Top,
            shaping: Default::default(),
            wrapping: Default::default(),
        },
        Point::new(2., 4.),
        Color::BLACK,
        Rectangle {
            width: 30.,
            ..CANVAS
        },
    );
    let mut pixels = tiny_skia::Pixmap::new(128, 96).unwrap();
    paint(&mut renderer, 1., &mut pixels, &[CANVAS]);
    assert!(pixels.pixels().iter().any(|p| p.red() < 255));
    assert!(
        pixels
            .pixels()
            .chunks_exact(128)
            .all(|line| line[30..].iter().all(|p| p.red() == 255))
    );
}

#[cfg(feature = "image")]
#[test]
fn annotation_repaints_only_changed_pixels_and_their_filter_edges() {
    use crate::core::image::{Handle, Image, Renderer as _};
    let frame = |bounds, edit: bool| {
        let mut r = scene(None, 0.);
        let mut rgba = [12, 100, 37, 255].repeat(259 * 195);
        if edit {
            for (x, y) in [(63, 63), (64, 63), (258, 194)] {
                let offset = (y * 259 + x) * 4;
                rgba[offset..offset + 4].copy_from_slice(&[250, 2, 55, 130]);
            }
        }
        r.draw_image(
            Image::new(Handle::from_rgba(259, 195, rgba)),
            bounds,
            CANVAS,
        );
        r
    };
    let fit = CANVAS.shrink(3.25);
    let layer = |edit| frame(fit, edit).layers()[0].clone();
    let damage = Layer::damage(&layer(false), &layer(true));
    assert_eq!(damage.len(), 2);
    assert!(
        damage.iter().map(Rectangle::area).sum::<f32>() < CANVAS.area() / 4.
    );
    assert!(Layer::damage(&layer(false), &layer(false)).is_empty());
    let zoom = Rectangle {
        x: -67.25,
        y: -79.5,
        width: 518.,
        height: 390.,
    };
    for scale in [1., 1.25, 1.5, 2.] {
        for bounds in [fit, zoom] {
            check(scale, frame(bounds, false), frame(bounds, true), None);
            check(scale, frame(bounds, true), frame(bounds, false), None);
        }
        check(scale, frame(fit, true), frame(zoom, true), None);
    }
}

#[cfg(feature = "geometry")]
#[test]
fn partial_repaint_keeps_capture_handles_and_dimmer_stable() {
    use crate::graphics::geometry::Style;
    let overlay = || {
        let mut r = scene(None, 0.);
        r.fill_quad(
            Quad {
                bounds: CANVAS,
                ..Default::default()
            },
            Color::BLACK.scale_alpha(0.48),
        );
        let (layer, transform) = r.layers.current_mut();
        layer.draw_primitive_group(
            vec![crate::Primitive::Fill {
                path: tiny_skia::PathBuilder::from_circle(52., 28., 4.5)
                    .unwrap(),
                paint: crate::geometry::into_paint(Style::Solid(Color::WHITE)),
                rule: tiny_skia::FillRule::Winding,
            }],
            CANVAS,
            transform,
        );
        r
    };
    for scale in [1., 1.25, 1.5, 2.] {
        check(scale, overlay(), overlay(), Some(CANVAS.shrink(22.5)));
    }
}

#[cfg(feature = "image")]
#[test]
fn annotation_preview_preserves_exposed_and_translucent_backgrounds() {
    use crate::core::image::{Handle, Image, Renderer as _};
    let preview = |alpha| {
        let mut r = scene(None, 0.);
        r.fill_quad(
            Quad {
                bounds: CANVAS,
                ..Default::default()
            },
            Color::from_rgb8(18, 35, 60),
        );
        r.start_layer(CANVAS.shrink(8.));
        let handle =
            Handle::from_rgba(166, 124, [180, 30, 95, alpha].repeat(166 * 124));
        r.draw_image(Image::new(handle), CANVAS, CANVAS.shrink(16.));
        r.end_layer();
        r
    };
    for alpha in [155, 255] {
        for inset in [4., 12., 24.] {
            check(
                1.25,
                preview(alpha),
                preview(alpha),
                Some(CANVAS.shrink(inset)),
            );
        }
    }
}

#[cfg(feature = "image")]
#[test]
fn scrolling_mixed_content_repaints_like_a_clean_frame() {
    use crate::core::{
        Point, Text,
        image::{Handle, Image, Renderer as _},
        text::Renderer as _,
    };
    let icon = Handle::from_rgba(32, 32, [180u8, 30, 60, 165].repeat(32 * 32));
    let viewport = Rectangle {
        x: 8.5,
        y: 11.5,
        width: 103.25,
        height: 66.75,
    };
    let content = |offset: f32| {
        let mut r = scene(None, 0.);
        r.fill_quad(
            Quad {
                bounds: CANVAS,
                ..Default::default()
            },
            Color::from_rgb8(36, 40, 47),
        );
        for i in 0..4 {
            let y = 14.5 + i as f32 * 22.0 - offset;
            r.draw_image(
                Image::new(icon.clone()),
                Rectangle {
                    x: 9.25,
                    y,
                    width: 18.,
                    height: 18.,
                },
                viewport,
            );
            r.fill_text(
                Text {
                    content: format!("翻译 M{i} · café"),
                    bounds: Size::new(95., 20.),
                    size: Pixels(13.),
                    font: Font::default(),
                    line_height: Default::default(),
                    align_x: Default::default(),
                    align_y: crate::core::alignment::Vertical::Top,
                    shaping: Default::default(),
                    wrapping: Default::default(),
                },
                Point::new(31.25, y),
                Color::WHITE.scale_alpha(0.85),
                viewport,
            );
        }
        r
    };
    for scale in [1., 1.25, 1.5, 2.] {
        check(scale, content(0.), content(7.25), None);
        for x in [9.5, 25.25, 44.75, 86.5] {
            check(
                scale,
                content(7.25),
                content(7.25),
                Some(Rectangle {
                    x,
                    y: 15.125,
                    width: 10.25,
                    height: 33.5,
                }),
            );
        }
    }
}

#[test]
fn offscreen_capture_handles_empty_and_fractional_viewports() {
    use crate::core::renderer::Headless;
    let mut r = scene(None, 0.);
    assert!(r.screenshot(Size::new(0, 32), 1., Color::BLACK).is_empty());
    let rgba =
        r.screenshot(Size::new(96, 72), 0.75, Color::from_rgb8(210, 133, 21));
    assert_eq!(rgba.len(), 96 * 72 * 4);
    assert!(rgba.chunks_exact(4).all(|p| p == [210, 133, 21, 255]));
}

/// Compare medians on the same host and build profile. This measures
/// CPU rasterization only, excluding presentation, layout and input.
#[test]
#[ignore = "manual timing, run in release mode"]
fn measure_menu_repaint() {
    use crate::core::Point;
    let mut r = Renderer::new(Font::default(), Pixels(14.));
    let viewport = Viewport::with_physical_size(Size::new(720, 800), 2.);
    let mut pixels = tiny_skia::Pixmap::new(720, 800).unwrap();
    let mut mask = tiny_skia::Mask::new(720, 800).unwrap();
    let canvas = Rectangle::with_size(viewport.logical_size());
    r.reset(canvas);
    r.fill_quad(
        Quad {
            bounds: Rectangle {
                x: 100.,
                y: 36.,
                width: 225.,
                height: 290.,
            },
            border: Border::default()
                .rounded(10.)
                .color(Color::from_rgb8(220, 221, 225))
                .width(1.),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.13),
                offset: Vector::new(0., 3.),
                blur_radius: 10.,
            },
            ..Default::default()
        },
        Color::WHITE,
    );
    for i in 0..9 {
        let y = 43. + 30. * (i as f32);
        let rect = Rectangle {
            x: 104.,
            y,
            width: 217.,
            height: 29.,
        };
        r.fill_quad(
            Quad {
                bounds: rect,
                border: Border::default().rounded(6.),
                ..Default::default()
            },
            Color::from_rgb8(235, 238, 245),
        );
        crate::core::text::Renderer::fill_text(
            &mut r,
            crate::core::Text {
                content: format!("设置  OCR Preview {i}"),
                bounds: Size::new(190., 26.),
                size: Pixels(14.),
                font: Font::default(),
                line_height: Default::default(),
                align_x: Default::default(),
                align_y: crate::core::alignment::Vertical::Top,
                shaping: Default::default(),
                wrapping: Default::default(),
            },
            Point::new(111., y + 4.),
            Color::BLACK,
            rect,
        );
    }
    for (name, d) in [
        ("full", canvas),
        (
            "hover",
            Rectangle {
                x: 102.,
                y: 72.,
                width: 221.,
                height: 62.,
            },
        ),
    ] {
        let mut samples = Vec::new();
        for _ in 0..7 {
            let t = std::time::Instant::now();
            for _ in 0..40 {
                r.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &[d],
                    Color::WHITE,
                );
                let _ = std::hint::black_box(&pixels);
            }
            samples.push(t.elapsed().as_micros() / 40);
        }
        samples.sort();
        println!("{} {} us/frame", name, samples[3]);
    }
}

#[test]
fn partial_repaint_across_rounded_corners_is_stable() {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut quad = menu(44.);
        quad.border.width = 1.;
        quad.border.color = Color::from_rgb8(150, 150, 180);
        check(
            scale,
            scene(Some(quad), 16.),
            scene(Some(quad), 16.),
            Some(Rectangle {
                x: 40.25,
                y: 9.,
                width: 18.,
                height: 15.,
            }),
        );
    }
}

#[test]
fn resize_replaces_a_stale_mask_before_partial_paint() {
    let mut renderer = scene(Some(menu(24.)), 32.);
    let mut pixels = tiny_skia::Pixmap::new(192, 144).unwrap();
    let mut mask = tiny_skia::Mask::new(8, 4).unwrap();
    let area = Rectangle {
        x: 30.,
        y: 34.,
        width: 20.,
        height: 9.,
    };
    renderer.draw(
        &mut pixels.as_mut(),
        &mut mask,
        &Viewport::with_physical_size(Size::new(192, 144), 1.5),
        &[area],
        Color::WHITE,
    );
    assert_eq!((mask.width(), mask.height()), (192, 144));
    assert_eq!(pixels.pixel(45, 51).unwrap().alpha(), 255);
    assert_eq!(pixels.pixel(44, 51).unwrap().alpha(), 0);
}

#[test]
fn translucent_panel_preserves_shadow_and_premultiplied_alpha() {
    let mut r = scene(None, 0.);
    let mut q = menu(32.);
    q.shadow.color = Color::from_rgba8(240, 120, 0, 0.5);
    q.shadow.blur_radius = 0.;
    r.fill_quad(q, Color::WHITE.scale_alpha(0.5));
    let mut pixels = tiny_skia::Pixmap::new(128, 96).unwrap();
    r.draw(
        &mut pixels.as_mut(),
        &mut tiny_skia::Mask::new(128, 96).unwrap(),
        &Viewport::with_physical_size(Size::new(128, 96), 1.),
        &[CANVAS],
        Color::TRANSPARENT,
    );
    let center = pixels.pixel(56, 44).unwrap();
    assert!((190..=193).contains(&center.alpha()));
    assert!(
        pixels
            .pixels()
            .iter()
            .all(|p| p.red().max(p.green()).max(p.blue()) <= p.alpha())
    );
}
