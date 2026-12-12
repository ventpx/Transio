//! Same-page links use the actual laid-out position in this result card.
use crate::Message;
use iced::{
    Rectangle, Task, Vector,
    advanced::widget::{
        self, Id, Operation,
        operation::{Outcome, Scrollable, scrollable::AbsoluteOffset},
    },
};

type Destination = (Id, AbsoluteOffset);

pub fn jump(id: Id) -> Task<Message> {
    widget::operate(Locate {
        id,
        parent: None,
        entering: None,
        target: None,
    })
    .then(|(scrollable, offset)| iced::widget::operation::scroll_to(scrollable, offset))
}

struct Locate {
    id: Id,
    parent: Option<(Id, f32)>,
    entering: Option<(Id, f32)>,
    target: Option<Destination>,
}

impl Operation<Destination> for Locate {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<Destination>)) {
        if let Some(scope) = self.entering.take() {
            let old = self.parent.replace(scope);
            visit(self);
            self.parent = old;
        } else {
            visit(self);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _: Rectangle,
        content: Rectangle,
        _: Vector,
        _: &mut dyn Scrollable,
    ) {
        self.entering = id.map(|id| (id.clone(), content.y));
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.id)
            && let Some((parent, top)) = &self.parent
        {
            self.target = Some((
                parent.clone(),
                AbsoluteOffset {
                    x: 0.,
                    y: (bounds.y - top).max(0.),
                },
            ));
        }
    }

    fn finish(&self) -> Outcome<Destination> {
        self.target.clone().map_or(Outcome::None, Outcome::Some)
    }
}
