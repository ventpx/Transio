//! Vision can omit every observation when a page consists solely of vertically
//! arranged, upright CJK characters. Fallbacks can produce stray Latin text.
//! Reflow only regular columns, preserving glyph orientation.
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, Luma, imageops};
use std::{ops::Range, path::Path};

/// Group nearby strokes into runs. Require actual foreground between two cuts,
/// so blank margins and the spaces separating columns never become symbols.
fn runs(ink: &[usize], tolerance: usize) -> Vec<Range<usize>> {
    let mut output: Vec<Range<usize>> = Vec::new();
    for (i, &count) in ink.iter().enumerate() {
        if count == 0 {
            continue;
        }
        if let Some(last) = output.last_mut()
            && i - last.end <= tolerance
        {
            last.end = i + 1;
        } else {
            output.push(i..i + 1);
        }
    }
    output
}

fn reflow(gray: &GrayImage) -> Option<GrayImage> {
    let (width, height) = (gray.width() as usize, gray.height() as usize);
    let borders = [
        gray[(0, 0)][0],
        gray[(gray.width() - 1, 0)][0],
        gray[(0, gray.height() - 1)][0],
        gray[(gray.width() - 1, gray.height() - 1)][0],
    ];
    let dark = borders.iter().filter(|&&v| v < 128).count() >= 3;
    let is_ink = |p: u8| if dark { p > 160 } else { p < 96 };
    let mut xs = vec![0; width];
    for row in gray.as_raw().chunks_exact(width) {
        for (ink, &pixel) in xs.iter_mut().zip(row) {
            *ink += usize::from(is_ink(pixel));
        }
    }
    let columns = runs(&xs, (width / 100).clamp(2, 8));
    if columns.is_empty() || columns.len() > 32 {
        return None;
    }
    let size = columns.iter().map(Range::len).max()?;
    if size < 8 || size > height / 2 {
        return None;
    }
    let mut source = Vec::new();
    for x in columns.into_iter().rev() {
        if x.len() < size / 2 {
            return None;
        }
        let ys = gray
            .as_raw()
            .chunks_exact(width)
            .map(|row| row[x.clone()].iter().filter(|p| is_ink(**p)).count())
            .collect::<Vec<_>>();
        let glyphs = runs(&ys, (size / 5).max(2));
        if glyphs.len() < 3
            || glyphs.len() > 128
            || glyphs.iter().any(|y| y.len() > size * 3 / 2)
            || glyphs.iter().filter(|y| y.len() >= size / 2).count() * 2 < glyphs.len()
        {
            return None;
        }
        source.push((x, glyphs));
    }
    let rows = source.len();
    let count = source.iter().map(|(_, glyphs)| glyphs.len()).max()?;
    let advance = size + (size / 8).max(2);
    let (w, h) = ((count + 2) * advance, (rows * 2 + 1) * advance);
    if w > 8192 || h > 8192 || w * h > 16_000_000 {
        return None;
    }
    let background = if dark { 0 } else { 255 };
    let mut result = GrayImage::from_pixel(w as u32, h as u32, Luma([background]));
    for (row, (x, glyphs)) in source.iter().enumerate() {
        for (column, y) in glyphs.iter().enumerate() {
            let glyph = imageops::crop_imm(
                gray,
                x.start as u32,
                y.start as u32,
                x.len() as u32,
                y.len() as u32,
            );
            let left = (1 + column) * advance + (advance - x.len()) / 2;
            let top = (1 + row * 2) * advance + size / 2 - y.len() / 2;
            imageops::replace(&mut result, &*glyph, left as i64, top as i64);
        }
    }
    Some(result)
}

fn prepare(path: &Path, language: &str) -> Option<GrayImage> {
    if !matches!(
        language.split('-').next(),
        Some("zh" | "ja" | "ko" | "lzh" | "" | "auto")
    ) {
        return None;
    }
    // HTTP requests are stored in extensionless temporary files.
    let decoder = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (width, height) = decoder.dimensions();
    if width < 8 || height < 24 || width.checked_mul(height)? > 16_000_000 {
        return None;
    }
    let gray = DynamicImage::from_decoder(decoder).ok()?.into_luma8();
    reflow(&gray)
}

pub fn retry(
    path: &Path,
    language: &str,
    engine: &str,
) -> Result<Option<crate::Observations>, String> {
    let Some(rows) = prepare(path, language) else {
        return Ok(None);
    };
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let horizontal = temp.path().join("rows.png");
    rows.save(&horizontal).map_err(|e| e.to_string())?;
    let result = if engine == "Tesseract" {
        crate::tesseract::recognize(&horizontal, language)?
    } else {
        crate::backend::recognize(&horizontal, language)?
    };
    Ok(result
        .0
        .iter()
        .any(|line| line.text.chars().any(crate::ocr::east_asian))
        .then_some(result))
}
