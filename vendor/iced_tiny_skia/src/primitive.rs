use crate::core::Rectangle;

#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// An axis-aligned, non-antialiased canvas rectangle.
    SolidRect(Rectangle, tiny_skia::Color),
    /// A path filled with some paint.
    Fill {
        /// The path to fill.
        path: tiny_skia::Path,
        /// The paint to use.
        paint: tiny_skia::Paint<'static>,
        /// The fill rule to follow.
        rule: tiny_skia::FillRule,
    },
    /// A path stroked with some paint.
    Stroke {
        /// The path to stroke.
        path: tiny_skia::Path,
        /// The paint to use.
        paint: tiny_skia::Paint<'static>,
        /// The stroke settings.
        stroke: tiny_skia::Stroke,
    },
}

impl Primitive {
    pub(crate) fn damage(a: &Self, b: &Self) -> Vec<Rectangle> {
        if a == b {
            return vec![];
        }
        // When a selection moves, the common interior of same-color
        // rectangles remains unchanged. Repaint only the surrounding strips.
        if let (Self::SolidRect(old, ca), Self::SolidRect(new, cb)) = (a, b)
            && ca == cb
            && let Some(inner) = old.intersection(new)
        {
            let outer = old.union(new);
            let right = inner.x + inner.width;
            let bottom = inner.y + inner.height;
            return [
                Rectangle {
                    height: inner.y - outer.y,
                    ..outer
                },
                Rectangle {
                    y: bottom,
                    height: outer.y + outer.height - bottom,
                    ..outer
                },
                Rectangle {
                    x: outer.x,
                    width: inner.x - outer.x,
                    ..inner
                },
                Rectangle {
                    x: right,
                    width: outer.x + outer.width - right,
                    ..inner
                },
            ]
            .into_iter()
            .filter(|r| r.width > 0.0 && r.height > 0.0)
            .collect();
        }
        vec![a.visible_bounds(), b.visible_bounds()]
    }

    /// Returns the visible bounds of the [`Primitive`].
    pub fn visible_bounds(&self) -> Rectangle {
        let (bounds, padding) = match self {
            Primitive::SolidRect(bounds, _) => return *bounds,
            Primitive::Fill { path, .. } => (path.bounds(), 1.0),
            Primitive::Stroke { path, stroke, .. } => {
                // Include hairlines, caps and projecting miter joins.
                (
                    path.bounds(),
                    1.0 + stroke.width * 0.5 * stroke.miter_limit.max(2.0),
                )
            }
        };

        Rectangle {
            x: bounds.x(),
            y: bounds.y(),
            width: bounds.width(),
            height: bounds.height(),
        }
        .expand(padding)
    }
}
