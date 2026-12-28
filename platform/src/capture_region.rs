//! Physical desktop coordinates. A selection includes both cursor pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Region {
    pub fn selection(self, start: (i32, i32), end: (i32, i32)) -> Option<Self> {
        let span = |a: i32, b: i32, origin: i32, length: i32| {
            let low = a.min(b).max(origin);
            let high = a.max(b).min(origin + (length - 1));
            (high > low).then(|| (low, high - low + 1))
        };
        let (x, width) = span(start.0, end.0, self.x, self.width)?;
        let (y, height) = span(start.1, end.1, self.y, self.height)?;
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Region = Region {
        x: -1920,
        y: -200,
        width: 4480,
        height: 1640,
    };

    #[test]
    fn reverse_drag_across_monitors_keeps_physical_coordinates() {
        let from = (127, 29);
        let to = (-128, -70);
        let area = Some(Region {
            x: -128,
            y: -70,
            width: 256,
            height: 100,
        });
        assert_eq!(DESKTOP.selection(from, to), area);
        assert_eq!(DESKTOP.selection(to, from), area);
    }

    #[test]
    fn clamps_edges_and_rejects_clicks_and_lines() {
        assert_eq!(
            DESKTOP.selection((-2000, -201), (2560, 1440)),
            Some(DESKTOP)
        );
        assert_eq!(DESKTOP.selection((50, 3), (50, 3)), None);
        assert_eq!(DESKTOP.selection((50, 3), (120, 3)), None);
        assert_eq!(DESKTOP.selection((50, 3), (50, 120)), None);
        assert_eq!(DESKTOP.selection((-2000, 0), (-1960, 20)), None);
    }
}
