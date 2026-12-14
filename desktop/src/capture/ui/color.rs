use super::*;

pub(super) fn rgb(color: u32) -> Color {
    let [_, r, g, b] = color.to_be_bytes();
    Color::from_rgb8(r, g, b)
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
