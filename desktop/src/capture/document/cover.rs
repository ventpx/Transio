//! Center-cropped Triangle sampling. A narrow screenshot can expose just a
//! sliver of a wallpaper. Only the visible coordinates need filter weights.
use image::{Rgba, RgbaImage};

struct Axis {
    offsets: Vec<usize>,
    taps: Vec<(u32, f32)>,
}

impl Axis {
    fn new(source: u32, visible: u32, scaled: u64) -> Self {
        let crop = (scaled - visible as u64) / 2;
        let ratio = source as f32 / scaled as f32;
        let support = ratio.max(1.);
        let mut offsets = Vec::with_capacity(visible as usize + 1);
        let mut taps = Vec::with_capacity(2 * visible as usize);
        offsets.push(0);
        for pos in crop..crop + visible as u64 {
            let center = (pos as f32 + 0.5) * ratio - 0.5;
            let left = (center - support).floor() as u32;
            let right = ((center + support).ceil() as u32).min(source);
            let start = taps.len();
            let mut sum = 0.;
            for i in left..right {
                let weight = 1. - ((i as f32 - center) / support).abs();
                if weight > 0. {
                    sum += weight;
                    taps.push((i, weight));
                }
            }
            for (_, weight) in &mut taps[start..] {
                *weight /= sum;
            }
            offsets.push(taps.len());
        }
        Self { offsets, taps }
    }

    fn at(&self, pos: u32) -> &[(u32, f32)] {
        let pos = pos as usize;
        &self.taps[self.offsets[pos]..self.offsets[pos + 1]]
    }
}

pub(super) struct Cover<'a> {
    source: &'a RgbaImage,
    x: Axis,
    y: Axis,
}

impl<'a> Cover<'a> {
    pub(super) fn new(source: &'a RgbaImage, w: u32, h: u32) -> Self {
        let scale = (w as f64 / source.width() as f64).max(h as f64 / source.height() as f64);
        let scaled = |len: u32| (len as f64 * scale).round() as u64;
        Self {
            source,
            x: Axis::new(source.width(), w, scaled(source.width())),
            y: Axis::new(source.height(), h, scaled(source.height())),
        }
    }

    pub(super) fn pixel(&self, x: u32, y: u32) -> Rgba<u8> {
        // Match image::resize_to_fill's vertical pass before horizontal
        // accumulation, without storing a full intermediate float image.
        let mut result = [0.; 4];
        let rows = self.y.at(y);
        for &(sx, wx) in self.x.at(x) {
            let mut column = [0.; 4];
            for &(sy, wy) in rows {
                let pixel = self.source[(sx, sy)];
                for c in 0..4 {
                    column[c] += pixel[c] as f32 * wy;
                }
            }
            for c in 0..4 {
                result[c] += column[c] * wx;
            }
        }
        Rgba(result.map(|v| v.round() as u8))
    }
}

// The blur needs every pixel of a small thumbnail. Reuse one row of
// vertical sums instead of allocating a source-width float image.
pub(super) fn thumbnail(source: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    if source.dimensions() == (w, h) {
        return source.clone();
    }
    let xs = Axis::new(source.width(), w, w.into());
    let ys = Axis::new(source.height(), h, h.into());
    let width = source.width() as usize;
    let pixels = source.as_raw().as_chunks::<4>().0;
    let mut row = vec![[0f32; 4]; width];
    let mut result = RgbaImage::new(w, h);
    for y in 0..h {
        row.fill([0.; 4]);
        for &(sy, wy) in ys.at(y) {
            let start = sy as usize * width;
            for (dst, src) in row.iter_mut().zip(&pixels[start..start + width]) {
                for c in 0..4 {
                    dst[c] += src[c] as f32 * wy;
                }
            }
        }
        for x in 0..w {
            let mut px = [0.; 4];
            for &(sx, wx) in xs.at(x) {
                for c in 0..4 {
                    px[c] += row[sx as usize][c] * wx;
                }
            }
            result[(x, y)] = Rgba(px.map(|v| v.round() as u8));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_center_cropped_triangle_including_alpha() {
        for (w, h) in [(1, 1), (1, 23), (32, 1), (19, 30), (130, 57)] {
            let source = RgbaImage::from_fn(w, h, |x, y| {
                Rgba([
                    (x * 51) as u8,
                    (y * 33) as u8,
                    (x * y) as u8,
                    ((x + y) * 39) as u8,
                ])
            });
            for (ow, oh) in [(w, h), (3, 5), (47, 31), (64, 90), (71, 2)] {
                assert_eq!(
                    thumbnail(&source, ow, oh),
                    image::imageops::resize(&source, ow, oh, image::imageops::FilterType::Triangle)
                );
                let cover = Cover::new(&source, ow, oh);
                let expected = image::DynamicImage::ImageRgba8(source.clone())
                    .resize_to_fill(ow, oh, image::imageops::FilterType::Triangle)
                    .into_rgba8();
                for (x, y, p) in expected.enumerate_pixels() {
                    assert_eq!(cover.pixel(x, y), *p, "{w}x{h} to {ow}x{oh} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn panorama_weights_scale_with_visible_dimensions() {
        let source = RgbaImage::from_pixel(8000, 1, Rgba([20, 45, 67, 123]));
        let cover = Cover::new(&source, 1, 8000);
        assert!(cover.x.taps.len() <= 2);
        assert!(cover.y.taps.len() <= 8000);
        assert_eq!(cover.pixel(0, 7999), source[(0, 0)]);
    }
}
