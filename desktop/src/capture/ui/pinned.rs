use super::*;
use iced::advanced::mouse;

pub(super) struct Pin(pub Id);

#[derive(Default)]
pub(super) struct Gesture {
    press: Option<Point>,
    click: Option<mouse::Click>,
}

impl canvas::Program<Action, Theme> for Pin {
    type State = Gesture;

    fn update(
        &self,
        state: &mut Gesture,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        use mouse::{Button, Event::*};
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        let action = match event {
            ButtonPressed(Button::Right) if cursor.is_over(bounds) => Action::Close(self.0),
            ButtonPressed(Button::Left) => {
                state.press = cursor.position_over(bounds);
                return None;
            }
            CursorMoved { position }
                if state.press.is_some_and(|p| p.distance(*position) >= 3.) =>
            {
                // Starting a native drag on mouse-down can consume mouse-up.
                // Only hand off after motion and discard both click candidates.
                *state = Gesture::default();
                Action::Drag(self.0)
            }
            ButtonReleased(Button::Left) => {
                let press = state.press.take()?;
                let pos = cursor.position_over(bounds)?;
                if press.distance(pos) >= 3. {
                    state.click = None;
                    return None;
                }
                let click = mouse::Click::new(pos, Button::Left, state.click);
                state.click = Some(click);
                if click.kind() != mouse::click::Kind::Double {
                    return None;
                }
                Action::Close(self.0)
            }
            _ => return None,
        };
        Some(canvas::Action::publish(action).and_capture())
    }

    fn draw(
        &self,
        _: &Gesture,
        _: &iced::Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        vec![]
    }

    fn mouse_interaction(&self, _: &Gesture, _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::Grab
    }
}
