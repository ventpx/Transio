//! Based on capcap's ScrollFrameMatcher / ScrollStitcher and ScrollSnap.
//! See LICENSE-capcap and LICENSE-ScrollSnap. Coordinates are backing pixels.
use image::RgbaImage;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Appended,
    Revisited,
    Still,
    Lost,
    Limit,
}

pub struct Stitcher {
    pub canvas: RgbaImage,
    anchor: RgbaImage,
    position: i32,
    frames: usize,
}

impl Stitcher {
    pub fn new(first: RgbaImage) -> Self {
        Self {
            canvas: first.clone(),
            anchor: first,
            position: 0,
            frames: 1,
        }
    }

    pub fn add(&mut self, next: RgbaImage) -> Outcome {
        if self.anchor == next {
            return Outcome::Still;
        }
        let Some((shift, join)) = align(&self.anchor, &next) else {
            return Outcome::Lost;
        };
        let position = self.position + shift;
        let height = position + next.height() as i32;
        let outcome = if height > self.canvas.height() as i32 {
            let stride = next.width() as usize * 4;
            if self.frames >= 100 || height as usize * stride > 256 * 1024 * 1024 {
                return Outcome::Limit;
            }
            // Replace the overlapping tail at verified moving content. This
            // preserves the first header and keeps only the latest fixed footer.
            let mut bytes = std::mem::take(&mut self.canvas).into_raw();
            bytes.truncate((position + join) as usize * stride);
            bytes.extend_from_slice(&next.as_raw()[join as usize * stride..]);
            self.canvas = RgbaImage::from_raw(next.width(), height as u32, bytes).unwrap();
            self.frames += 1;
            Outcome::Appended
        } else {
            Outcome::Revisited
        };
        self.position = position;
        self.anchor = next;
        outcome
    }
}

// Three independent horizontal regions. Unique rows propose offsets, then
// multiple vertical bands must agree, even if a sidebar is stationary.
fn align(old: &RgbaImage, new: &RgbaImage) -> Option<(i32, i32)> {
    let (w, h) = old.dimensions();
    if new.dimensions() != (w, h) || w < 12 || h < 24 {
        return None;
    }
    let h = h as i32;
    let signature = |img: &RgbaImage, col: u32| -> Vec<[u8; 24]> {
        (0..h)
            .map(|y| {
                std::array::from_fn(|i| {
                    let x = (w * (col * 24 + i as u32) + w / 2) / 72;
                    let [r, g, b, _] = img.get_pixel(x, y as u32).0;
                    ((r as u16 + g as u16 * 2 + b as u16) / 4) as u8
                })
            })
            .collect()
    };
    let mut votes = HashMap::<i32, Vec<i32>>::new();
    for col in 0..3 {
        let a = signature(old, col);
        let b = signature(new, col);
        let mut rows = HashMap::new();
        for (y, row) in a.iter().enumerate() {
            rows.entry(*row).and_modify(|v| *v = -1).or_insert(y as i32);
        }
        let mut shifts = HashMap::<i32, usize>::new();
        for (y, row) in b.iter().enumerate() {
            if let Some(&iy) = rows.get(row)
                && iy >= 0
                && iy != y as i32
            {
                *shifts.entry(iy - y as i32).or_default() += 1;
            }
        }
        let mut candidates: Vec<_> = shifts.into_iter().collect();
        candidates.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
        let mut valid = None;
        for (d, count) in candidates.into_iter().take(5) {
            if count < 3 || h - d.abs() < (h / 5).max(12) {
                continue;
            }
            let mut hits = vec![];
            let mut moving = 0;
            for y in (-d).max(0)..h - d.max(0) {
                let row = &b[y as usize];
                if row == &a[y as usize] {
                    continue;
                }
                moving += 1;
                let other = &a[(y + d) as usize];
                if row
                    .iter()
                    .zip(other)
                    .filter(|(x, z)| x.abs_diff(**z) > 8)
                    .count()
                    <= 2
                {
                    hits.push(y);
                }
            }
            if hits.len() >= 4
                && hits.len() * 4 >= moving * 3
                && hits.last()? - hits.first()? >= (h - d.abs()) / 3
            {
                if valid.is_some() {
                    valid = None;
                    break;
                }
                valid = Some((d, hits[hits.len() / 2]));
            }
        }
        if let Some((d, y)) = valid {
            votes.entry(d).or_default().push(y)
        }
    }
    votes
        .into_iter()
        .find(|(_, v)| v.len() >= 2)
        .map(|(d, v)| (d, v[0]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    fn frame(top: u32) -> RgbaImage {
        RgbaImage::from_fn(120, 100, |x, y| {
            let v = if !(6..94).contains(&y) {
                0
            } else {
                ((y + top) * 31 + x * 17) as u8
            };
            Rgba([v, v, v, 255])
        })
    }
    #[test]
    fn rollback_and_recovery() {
        let mut s = Stitcher::new(frame(0));
        assert_eq!(s.add(frame(30)), Outcome::Appended);
        let saved = s.canvas.clone();
        assert_eq!(s.add(frame(10)), Outcome::Revisited);
        assert_eq!(s.add(RgbaImage::new(120, 100)), Outcome::Lost);
        assert_eq!(s.add(frame(10)), Outcome::Still);
        assert_eq!(s.canvas, saved);
        assert_eq!(s.add(frame(50)), Outcome::Appended);
        assert_eq!(s.canvas.height(), 150);
        for y in 6..144 {
            assert_eq!(s.canvas.get_pixel(2, y)[0], (y * 31 + 34) as u8)
        }
        assert_eq!(s.canvas.get_pixel(2, 144)[0], 0);
    }
    #[test]
    fn reject_ambiguous_and_unrelated() {
        let f = |top| RgbaImage::from_fn(120, 100, |_, y| Rgba([((y + top) % 8u32) as u8; 4]));
        assert_eq!(align(&f(0), &f(1)), None);
        assert_eq!(align(&frame(0), &RgbaImage::new(90, 100)), None);
        let mut b = frame(20);
        for (x, _, p) in b.enumerate_pixels_mut() {
            if x < 40 {
                *p = Rgba([255; 4])
            }
        }
        assert_eq!(align(&frame(0), &b).unwrap().0, 20);
    }
}
