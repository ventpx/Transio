use super::*;

pub(super) fn rgb(color: u32) -> Color {
    let [_, r, g, b] = color.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

fn wheel() -> Handle {
    static WHEEL: std::sync::LazyLock<Handle> = std::sync::LazyLock::new(|| {
        let pixels = RgbaImage::from_fn(80, 80, |x, y| {
            let (x, y) = (x as f32 - 39.5, y as f32 - 39.5);
            let radius = x.hypot(y);
            let hue = (-y).atan2(x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            let [_, r, g, b] = Spectrum::at(hue, (radius / 64.).min(0.5)).to_be_bytes();
            let alpha = (40.5 - radius).clamp(0., 1.) * 255.;
            ::image::Rgba([r, g, b, alpha.round() as u8])
        });
        Handle::from_rgba(80, 80, pixels.into_raw())
    });
    WHEEL.clone()
}

pub(super) fn swatch(value: Option<u32>, current: u32) -> Ui<'static> {
    let (dot, selected, edit): (Ui, _, _) = match value {
        Some(c) => (
            container(space().width(16).height(16))
                .style(move |t: &Theme| container::Style {
                    background: Some(rgb(c).into()),
                    border: iced::Border::default()
                        .rounded(8)
                        .width(0.5)
                        .color(theme::ink(t).scale_alpha(0.16)),
                    ..Default::default()
                })
                .into(),
            c == current,
            Edit::Color(c),
        ),
        None => (
            image(wheel()).width(16).height(16).into(),
            !COLORS.contains(&current),
            Edit::Toggle(Panel::Color),
        ),
    };
    // Keep the same center and hit area for the swatch, ring and hover state.
    let ring = container(dot)
        .center(22)
        .style(move |t: &Theme| container::Style {
            border: iced::Border::default()
                .rounded(11)
                .width(if selected { 2. } else { 0. })
                .color(theme::link(t)),
            ..Default::default()
        });
    button(ring)
        .padding(2)
        .style(|t, status| button::Style {
            border: iced::Border::default().rounded(13),
            ..theme::quiet(t, status)
        })
        .on_press(Action::Change(edit))
        .into()
}

// Hue runs left to right. The top half mixes in white, the bottom black.
pub(super) struct Spectrum;
impl Spectrum {
    fn at(x: f32, y: f32) -> u32 {
        let h = x.clamp(0., 1.) * 6.;
        let channel = |offset: f32| {
            let primary = ((h + offset).rem_euclid(6.) - 3.).abs() - 1.;
            let main = primary.clamp(0., 1.);
            let shade = if y < 0.5 {
                1. - (1. - main) * y * 2.
            } else {
                main * (1. - y) * 2.
            };
            (shade * 255.).round() as u8
        };
        u32::from_be_bytes([0, channel(0.), channel(4.), channel(2.)])
    }
}
impl canvas::Program<Action, Theme> for Spectrum {
    type State = bool;
    fn update(
        &self,
        held: &mut bool,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(b) =>
            {
                *held = true
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if *held => {}
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *held => {
                *held = false;
                return Some(canvas::Action::capture());
            }
            _ => return None,
        }
        let p = local(cursor.land(), b)?;
        let c = Self::at(p.x / b.width, p.y / b.height);
        Some(canvas::Action::publish(Action::Change(Edit::Color(c))).and_capture())
    }
    fn draw(
        &self,
        _: &bool,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, b.size());
        for x in (0..b.width as usize).step_by(2) {
            for y in (0..b.height as usize).step_by(2) {
                let p = Point::new(x as f32, y as f32);
                frame.fill_rectangle(
                    p,
                    Size::new(2., 2.),
                    rgb(Self::at(p.x / b.width, p.y / b.height)),
                );
            }
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(
        &self,
        _: &bool,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(b) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::None
        }
    }
}
