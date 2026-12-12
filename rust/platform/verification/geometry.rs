#[path = "ocr_geometry.rs"]
mod ocr_geometry;
use ocr_geometry::{Line, PoetryStatistics};

pub fn bands(boxes: Vec<f64>) -> Result<String, String> {
    if !boxes.len().is_multiple_of(4) || !boxes.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Ok(String::new());
    }
    let lines = boxes
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(|(id, coords)| Line {
            text: id.to_string(),
            x: coords[0],
            y: coords[1],
            width: coords[2],
            height: coords[3],
        })
        .collect();
    Ok(ocr_geometry::bands(lines)
        .into_iter()
        .map(|band| {
            band.into_iter()
                .map(|column| {
                    column
                        .into_iter()
                        .map(|line| line.text)
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect::<Vec<_>>()
                .join(";")
        })
        .collect::<Vec<_>>()
        .join("|"))
}

pub fn newline(upper: f64, lower: f64, h1: f64, h2: f64, mean: f64) -> Result<bool, String> {
    let line = |y, height| Line {
        text: String::new(),
        x: 0.0,
        y,
        width: 0.0,
        height,
    };
    Ok(line(lower, h2).starts_line(&line(upper, h1), mean))
}

pub fn poetry(counts: Vec<i64>) -> Result<bool, String> {
    let Ok(
        [
            end,
            suffix,
            unpunctuated,
            words,
            punctuation,
            characters,
            lines,
        ],
    ) = <[i64; 7]>::try_from(counts)
    else {
        return Ok(false);
    };
    Ok(PoetryStatistics {
        end,
        suffix,
        unpunctuated,
        words,
        punctuation,
        characters,
        lines,
    }
    .is_poetry())
}
