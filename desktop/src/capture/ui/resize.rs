use super::*;

pub(super) struct Preview<'a> {
    pub area: Rectangle,
    pub render: Option<&'a Handle>,
    pub radius: f32,
}

impl canvas::Program<Action, Theme> for Preview<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, b.size());
        let art = self.area;
        if let Some(render) = self.render {
            // Only shade the desktop outside the image and under its corners.
            let inset = (self.radius + 1.).min(art.width.min(art.height) * 0.5);
            dim(&mut frame, art.shrink(inset), b.size());
            frame.draw_image(
                art,
                iced::advanced::image::Image::new(render.clone())
                    .filter_method(image::FilterMethod::Nearest)
                    .snap(true),
            );
        } else {
            dim(&mut frame, art, b.size());
        }
        vec![frame.into_geometry()]
    }
}

pub(super) struct Handles<'a> {
    pub screen: &'a Screen,
    pub rect: Rectangle,
    pub area: Rectangle,
    pub viewport: Size,
    pub resizing: Option<Rectangle>,
}

#[derive(Default)]
pub(super) struct Gesture {
    pointer: Option<Point>,
    anchor: Option<(Point, Edge)>,
}

#[derive(Clone, Copy)]
struct Edge(i8, i8);
const EDGES: [Edge; 8] = [
    Edge(-1, -1),
    Edge(1, -1),
    Edge(-1, 1),
    Edge(1, 1),
    Edge(0, -1),
    Edge(0, 1),
    Edge(-1, 0),
    Edge(1, 0),
];
impl Edge {
    fn position(self, r: Rectangle) -> Point {
        Point::new(
            r.center_x() + r.width * 0.5 * self.0 as f32,
            r.center_y() + r.height * 0.5 * self.1 as f32,
        )
    }
    fn resize(self, r: Rectangle, delta: iced::Vector, limit: Size) -> Rectangle {
        let axis = |dir, lo: f32, len: f32, d: f32, max: f32| {
            let hi = lo + len;
            let min = len.min(6.);
            match dir {
                -1 => {
                    let new = (lo + d).round().clamp(0., (hi - min).max(0.));
                    (new, hi - new)
                }
                1 => (lo, (hi + d).round().clamp((lo + min).min(max), max) - lo),
                _ => (lo, len),
            }
        };
        let (x, width) = axis(self.0, r.x, r.width, delta.x, limit.width);
        let (y, height) = axis(self.1, r.y, r.height, delta.y, limit.height);
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }
    fn cursor(self) -> mouse::Interaction {
        use mouse::Interaction::*;
        match (self.0, self.1) {
            (0, _) => ResizingVertically,
            (_, 0) => ResizingHorizontally,
            (x, y) if x == y => ResizingDiagonallyDown,
            _ => ResizingDiagonallyUp,
        }
    }
}
impl Handles<'_> {
    fn hit(&self, p: Point) -> Option<Edge> {
        EDGES
            .into_iter()
            .filter(|e| e.position(self.area).distance(p) < 7.)
            .min_by(|a, b| {
                a.position(self.area)
                    .distance(p)
                    .total_cmp(&b.position(self.area).distance(p))
            })
    }
}

impl canvas::Program<Action, Theme> for Handles<'_> {
    type State = Gesture;
    fn update(
        &self,
        g: &mut Gesture,
        event: &iced::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        let publish = |edge: Edge, delta: iced::Vector, done| {
            let delta = iced::Vector::new(
                delta.x * self.rect.width / self.viewport.width,
                delta.y * self.rect.height / self.viewport.height,
            );
            let r = edge.resize(self.rect, delta, self.screen.bounds.size());
            Some(canvas::Action::publish(Action::Change(Edit::Resize(r, done))).and_capture())
        };
        match event {
            mouse::Event::CursorMoved { position } => {
                let p = local(mouse::Cursor::Available(*position), b)?;
                let previous = g.pointer.replace(p);
                if let Some((start, edge)) = g.anchor {
                    return publish(edge, p - start, false);
                }
                if self.hit(p).is_some() || previous.and_then(|p| self.hit(p)).is_some() {
                    return Some(canvas::Action::request_redraw());
                }
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = g.pointer.or_else(|| cursor.position_in(b))?;
                g.anchor = Some((p, self.hit(p)?));
                return Some(canvas::Action::capture());
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if g.anchor.is_some() => {
                let (start, edge) = g.anchor.take()?;
                let delta = g.pointer.take().unwrap_or(start) - start;
                return publish(edge, delta, true);
            }
            _ => {}
        }
        None
    }
    fn draw(
        &self,
        g: &Gesture,
        renderer: &iced::Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, b.size());
        let r = self.area;
        selection_outline(&mut frame, r);
        let hover = cursor.position_in(b).and_then(|p| self.hit(p));
        let active = g.anchor.map(|(_, edge)| edge).or(hover);
        for edge in EDGES {
            let pos = edge.position(r);
            let radius = if active.is_some_and(|h| h.0 == edge.0 && h.1 == edge.1) {
                4.5
            } else {
                3.5
            };
            frame.fill(&canvas::Path::circle(pos, radius + 1.), Color::WHITE);
            frame.fill(&canvas::Path::circle(pos, radius), SELECTION_BLUE);
        }
        if hover.is_some() || self.resizing.is_some() {
            let region = self.screen.crop(self.resizing.unwrap_or(self.rect));
            let at = Point::new(
                r.x.min(b.width - 132.).max(0.),
                if r.y > 36. { r.y - 34. } else { r.y + 8. },
            );
            frame.fill(
                &canvas::Path::rounded_rectangle(at, Size::new(128., 24.), 7.into()),
                Color::BLACK.scale_alpha(0.73),
            );
            frame.with_clip(Rectangle::new(at, Size::new(128., 24.)), |frame| {
                frame.fill_text(canvas::Text {
                    content: format!("{} × {} px", region.w, region.h),
                    position: at + iced::Vector::new(9., 4.),
                    color: Color::WHITE,
                    size: 12.into(),
                    ..Default::default()
                });
            });
        }
        vec![frame.into_geometry()]
    }
    fn mouse_interaction(
        &self,
        g: &Gesture,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        g.anchor
            .map(|(_, e)| e)
            .or_else(|| self.hit(cursor.position_in(b)?))
            .map(Edge::cursor)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eight_handles_keep_the_opposite_edge_fixed() {
        let r = Rectangle {
            x: 20.,
            y: 15.,
            width: 50.,
            height: 30.,
        };
        for edge in EDGES {
            let opposite = Edge(-edge.0, -edge.1);
            for delta in [-300., 5., 300.] {
                let next = edge.resize(r, iced::Vector::new(delta, delta), Size::new(100., 100.));
                assert_eq!(opposite.position(next), opposite.position(r));
                assert!(next.x >= 0. && next.y >= 0. && next.width >= 6. && next.height >= 6.);
                assert!(next.x + next.width <= 100. && next.y + next.height <= 100.);
            }
        }
    }
}
