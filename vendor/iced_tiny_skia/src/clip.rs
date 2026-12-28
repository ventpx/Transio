//! A single lazy, rectangular mask shared by all draws in a frame.
use crate::core::{Rectangle, Size};

pub struct Clip<'a> {
    mask: &'a mut tiny_skia::Mask,
    last: Option<Rectangle<u32>>,
}

/// A run of glyphs shares a clip but only glyphs touching its edges
/// need the mask. The common interior case never touches mask memory.
pub struct Section<'a, 'b> {
    pub bounds: Rectangle,
    clip: &'a mut Clip<'b>,
}

impl Section<'_, '_> {
    pub fn mask(&mut self) -> Option<&tiny_skia::Mask> {
        self.clip.get(self.bounds)
    }
}

impl<'a> Clip<'a> {
    pub fn section(&mut self, bounds: Rectangle) -> Section<'_, 'a> {
        Section { bounds, clip: self }
    }

    pub fn new(mask: &'a mut tiny_skia::Mask) -> Self {
        Self { mask, last: None }
    }

    pub fn get(&mut self, bounds: Rectangle) -> Option<&tiny_skia::Mask> {
        let canvas = Rectangle::with_size(Size::new(
            self.mask.width() as f32,
            self.mask.height() as f32,
        ));
        if canvas.is_within(&bounds) {
            return None;
        }

        // A subpixel clip with no pixel centers must hide everything.
        let rect = bounds
            .intersection(&canvas)
            .and_then(Rectangle::snap)
            .unwrap_or_default();
        if self.last != Some(rect) {
            if let Some(old) = self.last {
                self.fill(old, 0);
            } else {
                self.mask.clear();
            }
            self.fill(rect, 255);
            self.last = Some(rect);
        }
        Some(self.mask)
    }

    fn fill(&mut self, rect: Rectangle<u32>, value: u8) {
        let stride = self.mask.width() as usize;
        let data = self.mask.data_mut();
        for y in rect.y..rect.y + rect.height {
            let start = y as usize * stride + rect.x as usize;
            data[start..start + rect.width as usize].fill(value);
        }
    }
}

/// Clear entire touched pixels. Fractional damage edges must never cut
/// through the antialiasing samples of the previous frame.
pub fn damage(bounds: Rectangle, canvas: Rectangle) -> Option<Rectangle> {
    let r = bounds.intersection(&canvas)?;
    let x = r.x.floor();
    let y = r.y.floor();
    Some(Rectangle {
        x,
        y,
        width: (r.x + r.width).ceil().min(canvas.width) - x,
        height: (r.y + r.height).ceil().min(canvas.height) - y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_changes_leave_no_stale_coverage() {
        let mut mask = tiny_skia::Mask::new(16, 8).unwrap();
        mask.data_mut().fill(71);
        let mut clip = Clip::new(&mut mask);
        for (x, width) in [(0., 4.), (8., 5.), (-2., 3.), (0., 0.1), (8., 5.)] {
            let bounds = Rectangle {
                x,
                y: 0.,
                width,
                height: 8.,
            };
            let mask = clip.get(bounds).unwrap();
            for (i, value) in mask.data().iter().enumerate() {
                let center = (i % 16) as f32 + 0.5;
                let inside = center >= x && center < x + width;
                assert_eq!(*value, if inside { 255 } else { 0 });
            }
        }
    }
}
