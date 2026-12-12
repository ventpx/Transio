//! Convert Tesseract's top-left pixel rectangles to the same normalized coordinates
//! as Vision. Preserve words within a line before applying column and paragraph layout.
use crate::{ocr::east_asian, ocr_geometry::Line};

pub fn parse(tsv: &str) -> Result<Vec<Line>, String> {
    if !tsv.starts_with("level\tpage_num\t") {
        // Some minimal Tesseract distributions lack configs/tsv and emit plain text.
        return Ok(vec![Line {
            text: tsv.trim_end().to_owned(),
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }]);
    }
    let mut size = None;
    let mut output = Vec::new();
    let mut last_word_end: Option<f64> = None;
    for row in tsv.lines().skip(1).filter(|row| !row.is_empty()) {
        let fields: Vec<_> = row.splitn(12, '\t').collect();
        if fields.len() < 11 {
            return Err("Tesseract returned an incomplete TSV record.".into());
        }
        let pixel = |at: usize| {
            fields[at]
                .parse::<u32>()
                .map(f64::from)
                .map_err(|_| "Tesseract returned invalid coordinates.".to_owned())
        };
        match fields[0] {
            "1" => {
                let (width, height) = (pixel(8)?, pixel(9)?);
                if width == 0.0 || height == 0.0 {
                    return Err("Tesseract returned an empty page.".into());
                }
                size = Some((width, height));
            }
            "4" => {
                last_word_end = None;
                let (w, h) = size.ok_or("Tesseract did not include page dimensions.")?;
                let (width, height) = (pixel(8)?, pixel(9)?);
                output.push(Line {
                    text: String::new(),
                    x: pixel(6)? / w,
                    y: 1.0 - (pixel(7)? + height) / h,
                    width: width / w,
                    height: height / h,
                });
            }
            "5" => {
                let Some(word) = fields.get(11).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let line = output
                    .last_mut()
                    .ok_or("Tesseract did not provide a line for a recognized word.")?;
                // A single TSV line may straddle two newspaper columns.
                // Keep a wide gutter out of both bounding boxes so the
                // normal band grouping can recover the reading order.
                let (w, h) = size.ok_or("Tesseract did not include page dimensions.")?;
                let left = pixel(6)?;
                let right = left + pixel(8)?;
                if let Some(previous) = last_word_end
                    && left - previous > (line.height * h * 3.).max(w * 0.08)
                {
                    let end = line.x + line.width;
                    let next = Line {
                        x: left / w,
                        y: line.y,
                        width: (end - left / w).max(0.0),
                        height: line.height,
                        text: word.to_string(),
                    };
                    line.width = (previous / w - line.x).max(0.);
                    output.push(next);
                    last_word_end = Some(right);
                    continue;
                }
                last_word_end = Some(right);
                if !line.text.is_empty()
                    && !(line.text.ends_with(east_asian) && word.starts_with(east_asian))
                {
                    line.text.push(' ');
                }
                line.text.push_str(word);
            }
            _ => {}
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_a_large_gutter_within_one_detected_row() {
        let tsv = "level\tpage_num\tblock_num\n1 1 0 0 0 0 0 0 1000 300 -1\n4 1 1 1 1 0 20 60 780 20 -1\n5 1 1 1 1 1 20 60 100 20 92 One\n5 1 1 1 1 2 600 60 200 20 95 Three".replace(' ', "\t");
        let lines = parse(&tsv).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "One");
        assert_eq!(lines[1].text, "Three");
        assert!(lines[0].x + lines[0].width < lines[1].x);
    }

    #[test]
    fn converts_top_left_origin_and_preserves_mixed_word_boundaries() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
            1\t1\t0\t0\t0\t0\t0\t0\t100\t200\t-1\t\n\
            4\t1\t1\t1\t1\t0\t10\t50\t80\t10\t-1\t\n\
            5\t1\t1\t1\t1\t1\t10\t50\t10\t10\t95\t中\n\
            5\t1\t1\t1\t1\t2\t20\t50\t10\t10\t95\t文\n\
            5\t1\t1\t1\t1\t3\t35\t50\t55\t10\t95\tEnglish\n";
        let lines = parse(tsv).unwrap();
        assert_eq!(lines[0].text, "中文 English");
        assert_eq!((lines[0].x, lines[0].y), (0.1, 0.7));
        assert!(parse("level\tpage_num\t\n4\t1\n").is_err());
    }
}
