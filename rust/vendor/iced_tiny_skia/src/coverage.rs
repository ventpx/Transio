//! Two samples on each axis for small monochrome glyphs. Work is performed
//! only on a cache miss, in device pixels, never on the entire window.
use cosmic_text::{
    CacheKey, CacheKeyFlags, FontSystem, Placement, SubpixelBin, SwashCache,
    SwashContent, SwashImage,
};

pub fn rasterize(
    cache: &mut SwashCache,
    fonts: &mut FontSystem,
    key: CacheKey,
) -> Option<SwashImage> {
    let size = f32::from_bits(key.font_size_bits);
    if size <= 18.0 && !key.flags.contains(CacheKeyFlags::PIXEL_FONT) {
        // The fractional origin belongs to the *original* physical grid.
        // At twice the scale an offset of .75 becomes 1 whole pixel + .5.
        let (dx, x_bin) = SubpixelBin::new(2.0 * key.x_bin.as_float());
        let (dy, y_bin) = SubpixelBin::new(2.0 * key.y_bin.as_float());
        let hi = CacheKey {
            font_size_bits: (size * 2.0).to_bits(),
            flags: key.flags | CacheKeyFlags::DISABLE_HINTING,
            x_bin,
            y_bin,
            ..key
        };
        if let Some(mut image) = cache.get_image_uncached(fonts, hi)
            && image.content == SwashContent::Mask
        {
            image.placement.left += dx;
            image.placement.top -= dy;
            reduce(&mut image);
            return Some(image);
        }
    }
    // Keep bitmap strikes, emoji, and HiDPI text at their intended size.
    cache.get_image_uncached(fonts, key)
}

fn reduce(image: &mut SwashImage) {
    let p = image.placement;
    if p.width == 0 || p.height == 0 {
        return;
    }
    // Align the mask to the baseline, including negative and odd bearings.
    // Missing samples beyond the outline are transparent.
    let left = p.left.div_euclid(2);
    let top = -(-p.top).div_euclid(2);
    let pad_x = (p.left - 2 * left) as u32;
    let pad_y = (2 * top - p.top) as u32;
    let width = (pad_x + p.width).div_ceil(2);
    let height = (pad_y + p.height).div_ceil(2);
    let mut sums = vec![0u16; (width * height) as usize];
    for (y, row) in image.data.chunks_exact(p.width as usize).enumerate() {
        let offset = ((y + pad_y as usize) / 2) * width as usize;
        for (x, &alpha) in row.iter().enumerate() {
            sums[offset + (x + pad_x as usize) / 2] += u16::from(alpha);
        }
    }
    image.data.clear();
    image.data.extend(sums.into_iter().map(|sum| {
        let a = (sum + 2) / 4;
        // Light optical compensation for thin CJK strokes on low-DPI panels.
        (a + a * (255 - a) / 1024) as u8
    }));
    image.placement = Placement {
        left,
        top,
        width,
        height,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_bearings_dont_shift_or_cut_the_ink() {
        let mut mask = SwashImage::new();
        mask.placement = Placement {
            left: -1,
            top: 3,
            width: 2,
            height: 2,
        };
        mask.data = vec![255; 4];
        reduce(&mut mask);
        assert_eq!((mask.placement.left, mask.placement.top), (-1, 2));
        assert_eq!((mask.placement.width, mask.placement.height), (2, 2));
        assert_eq!(mask.data, vec![75; 4]);
    }

    #[test]
    fn solid_and_transparent_regions_are_preserved() {
        let mut mask = SwashImage::new();
        mask.placement = Placement {
            left: 0,
            top: 2,
            width: 4,
            height: 2,
        };
        mask.data = vec![255, 255, 0, 0, 255, 255, 0, 0];
        reduce(&mut mask);
        assert_eq!(mask.data, vec![255, 0]);
    }
}
