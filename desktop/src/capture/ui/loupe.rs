//! A read-only overlay. It never samples the composited screen, so the
//! pointer, selection outline and loupe cannot appear in the color reading.
use super::*;
use iced::{Vector, keyboard};

pub(super) enum Loupe<'a> {
    Screen(&'a Screen, Language),
    Image(&'a Session, Language, Rectangle, f32, f32),
}

#[derive(Default)]
pub(super) struct State {
    shift: bool,
    pressed: bool,
    copied: bool,
}

struct Sample<'a> {
    bytes: &'a [u8],
    stride: u32,
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    coordinates: (u32, u32),
}
impl Sample<'_> {
    fn rgb(&self, dx: i32, dy: i32) -> [u8; 3] {
        let x = self.x.saturating_add_signed(dx).min(self.w - 1);
        let y = self.y.saturating_add_signed(dy).min(self.h - 1);
        let i = (y as usize * self.stride as usize + x as usize) * 4;
        [self.bytes[i], self.bytes[i + 1], self.bytes[i + 2]]
    }
    fn value(&self, hex: bool) -> String {
        let [r, g, b] = self.rgb(0, 0);
        if hex {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("rgb({r}, {g}, {b})")
        }
    }
}

pub(super) fn swatch(value: &str) -> Option<Color> {
    if let Some(raw) = value.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let mut components = raw.split(',').map(|s| s.trim().parse::<u8>().ok());
        return Some(Color::from_rgb8(
            components.next()??,
            components.next()??,
            components.next()??,
        ));
    }
    let rgb = u32::from_str_radix(value.trim_start_matches('#'), 16).ok()?;
    Some(Color::from_rgb8(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
}

impl Loupe<'_> {
    fn sample(&self, point: Point) -> Option<Sample<'_>> {
        let raw = |image: &RgbaImage, x: u32, y: u32| {
            (x.min(image.width() - 1), y.min(image.height() - 1))
        };
        match self {
            Self::Screen(screen, _) => {
                let image = &screen.pixels;
                let (w, h) = image.dimensions();
                let (x, y) = raw(
                    image,
                    (point.x * w as f32 / screen.bounds.width) as u32,
                    (point.y * h as f32 / screen.bounds.height) as u32,
                );
                Some(Sample {
                    bytes: image,
                    stride: w,
                    w,
                    h,
                    x,
                    y,
                    coordinates: (x, y),
                })
            }
            Self::Image(s, _, area, scale, pad) => {
                if !area.contains(point) {
                    return None;
                }
                let (w, h) = s.dimensions();
                let size = Size::new(w as f32 + pad * 2., h as f32 + pad * 2.);
                let offset = if s.zoom > 1. { s.offset } else { Vector::ZERO };
                let relative = point - area.position() + offset;
                let px = (relative.x - ((area.width - size.width * scale) * 0.5).max(0.)) / scale;
                let py = (relative.y - ((area.height - size.height * scale) * 0.5).max(0.)) / scale;
                if px < 0. || py < 0. || px >= size.width || py >= size.height {
                    return None;
                }
                let coordinates = (px as u32, py as u32);
                // Prefer original Retina samples when the on-screen preview
                // was downsampled. Use the rendered buffer for annotations.
                if s.editor.design.marks.is_empty()
                    && *pad == 0.
                    && s.editor.design.style.radius() == 0
                {
                    let stride = s.base.width();
                    let start = s
                        .source_crop()
                        .map_or(0, |r| (r.y as usize * stride as usize + r.x as usize) * 4);
                    return Some(Sample {
                        bytes: &s.base.as_raw()[start..],
                        stride,
                        w,
                        h,
                        x: coordinates.0,
                        y: coordinates.1,
                        coordinates,
                    });
                }
                let Handle::Rgba {
                    width,
                    height,
                    pixels,
                    ..
                } = &s.render
                else {
                    return None;
                };
                let x = ((px / size.width * *width as f32) as u32).min(width - 1);
                let y = ((py / size.height * *height as f32) as u32).min(height - 1);
                if pixels[(y as usize * *width as usize + x as usize) * 4 + 3] == 0 {
                    return None;
                }
                Some(Sample {
                    bytes: pixels,
                    stride: *width,
                    w: *width,
                    h: *height,
                    x,
                    y,
                    coordinates,
                })
            }
        }
    }
}

#[tokio::test]
async fn scaled_selection_shares_the_screen_but_samples_and_exports_only_the_crop() {
    let mut studio = Studio::default();
    let cfg = Config {
        enabled: true,
        ..Default::default()
    };
    let pixels = Arc::new(RgbaImage::from_fn(2400, 160, |x, y| {
        ::image::Rgba([x as u8, y as u8, (x + y) as u8, 255])
    }));
    let screen = Screen {
        monitor: 0,
        bounds: Rectangle::with_size(Size::new(1200., 80.)),
        pixels: pixels.clone(),
        windows: vec![],
    };
    let rect = Rectangle::new(Point::new(15., 10.), Size::new(1150., 50.));
    let original = screen.crop(rect).selection(&pixels).unwrap();
    let _ = studio.update(
        Action::Loaded(Ok(Some(Source::Screens(vec![screen])))),
        &cfg,
    );
    let id = *studio.screens.keys().next().unwrap();
    let _ = studio.update(Action::Chosen(id, rect), &cfg);
    let s = studio.session.as_mut().unwrap();
    assert!(s.scale < 1. && Arc::ptr_eq(&s.base, &pixels));
    assert_eq!(s.dimensions(), original.dimensions());
    let expected = Session::build_preview(&original, s.scale, None);
    assert_eq!(s.preview.as_ref().unwrap().pixels, expected.pixels);
    let loupe = Loupe::Image(s, Language(false), rect, 0.5, 0.);
    let sample = loupe.sample(rect.position()).unwrap();
    assert_eq!(sample.rgb(-1, -1), [30, 20, 50]);
    assert_eq!(sample.rgb(1, 1), [31, 21, 52]);
    let result = Export {
        output: Output::Copy,
        base: s.base.clone(),
        crop: s.source_crop(),
        source: None,
        design: s.editor.design.clone(),
        wall: None,
        endpoint: String::new(),
        history: false,
    }
    .run()
    .await
    .unwrap()
    .unwrap();
    assert_eq!(result.img, original);
    s.recrop(Rectangle::new(rect.position(), Size::new(400., 50.)), true)
        .unwrap();
    assert!(s.source_crop().is_none());
    assert_eq!(s.base.dimensions(), (800, 100));
    s.recrop(rect, true).unwrap();
    assert!(Arc::ptr_eq(&s.base, &pixels));
    assert_eq!(s.preview.as_ref().unwrap().pixels, expected.pixels);
}

fn origin(p: Point, b: Size) -> Point {
    let x = if p.x + 202. <= b.width {
        p.x + 20.
    } else {
        p.x - 196.
    };
    let y = if p.y + 197. <= b.height {
        p.y + 16.
    } else {
        p.y - 192.
    };
    Point::new(
        x.clamp(4., (b.width - 180.).max(4.)).round(),
        y.clamp(4., (b.height - 180.).max(4.)).round(),
    )
}

impl canvas::Program<Action, Theme> for Loupe<'_> {
    type State = State;
    fn update(
        &self,
        state: &mut State,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        use iced::Event;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => state.pressed = true,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.pressed = false
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                state.copied = false
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.shift = mods.shift();
                state.copied = false;
            }
            Event::Window(window::Event::Unfocused) => *state = State::default(),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat: false,
                ..
            }) if !state.pressed
                && !modifiers.command()
                && !modifiers.control()
                && !modifiers.alt()
                && !modifiers.logo()
                && matches!(key.as_ref(),keyboard::Key::Character(c) if c.eq_ignore_ascii_case("c")) =>
            {
                let value = self
                    .sample(cursor.position_in(b)?)?
                    .value(modifiers.shift());
                state.copied = true;
                return Some(canvas::Action::publish(Action::Sampled(Some(value))).and_capture());
            }
            _ => return None,
        }
        Some(canvas::Action::request_redraw())
    }
    fn draw(
        &self,
        state: &State,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if state.pressed {
            return vec![];
        }
        let Some(p) = cursor.position_in(b) else {
            return vec![];
        };
        let Some(sample) = self.sample(p) else {
            return vec![];
        };
        let lang = match self {
            Self::Screen(_, l) | Self::Image(_, l, ..) => *l,
        };
        let mut frame = canvas::Frame::new(renderer, b.size());
        let at = origin(p, b.size());
        let point = |x, y| at + Vector::new(x, y);
        let path = canvas::Path::rounded_rectangle(at, Size::new(176., 176.), 12.into());
        frame.fill(&path, Color::from_rgba8(30, 30, 33, 0.96));
        frame.stroke(
            &path,
            canvas::Stroke::default()
                .with_color(Color::WHITE.scale_alpha(0.35))
                .with_width(1.),
        );
        for y in -5..=5 {
            for x in -9..=9 {
                let [r, g, b] = sample.rgb(x, y);
                frame.fill_rectangle(
                    point(84. + x as f32 * 8., 49. + y as f32 * 8.),
                    Size::new(8., 8.),
                    Color::from_rgb8(r, g, b),
                );
            }
        }
        let tint = SELECTION_BLUE.scale_alpha(0.26);
        frame.fill_rectangle(point(12., 49.), Size::new(152., 8.), tint);
        frame.fill_rectangle(point(84., 9.), Size::new(8., 88.), tint);
        let [r, g, b] = sample.rgb(0, 0);
        let color = Color::from_rgb8(r, g, b);
        frame.fill_rectangle(point(84., 49.), Size::new(8., 8.), color);
        for (size, color) in [(10., Color::BLACK), (8., Color::WHITE)] {
            frame.stroke_rectangle(
                point(88. - size / 2., 53. - size / 2.),
                Size::new(size, size),
                canvas::Stroke::default().with_color(color),
            );
        }
        let swatch =
            canvas::Path::rounded_rectangle(point(12., 106.), Size::new(15., 15.), 4.into());
        frame.fill(&swatch, color);
        frame.stroke(
            &swatch,
            canvas::Stroke::default().with_color(Color::WHITE.scale_alpha(0.6)),
        );
        // Limit text damage to the panel while the pointer moves.
        frame.with_clip(Rectangle::new(at, Size::new(176., 176.)), |frame| {
            let mut label = |content: String, x, y, size, alpha| {
                frame.fill_text(canvas::Text {
                    content,
                    position: point(x, y),
                    size: iced::Pixels(size),
                    color: Color::WHITE.scale_alpha(alpha),
                    shaping: iced::widget::text::Shaping::Advanced,
                    ..Default::default()
                });
            };
            label(sample.value(state.shift), 34., 104., 13., 1.);
            let (x, y) = sample.coordinates;
            label(format!("X {x}   Y {y}"), 12., 127., 12., 0.8);
            let hint = if state.copied {
                lang.l("Copied", "已复制颜色")
            } else if state.shift {
                lang.l(
                    "C  Copy   ·   Release for RGB",
                    "C 复制  ·  松开 Shift 看 RGB",
                )
            } else {
                lang.l("C  Copy   ·   Shift  HEX", "C 复制颜色  ·  Shift 看 HEX")
            };
            label(hint.into(), 12., 148., 11., 0.88);
        });
        vec![frame.into_geometry()]
    }
}
