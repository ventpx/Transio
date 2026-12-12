//! Layout calculations shared by Vision, WinRT and Tesseract. The origin is the bottom
//! left corner, and both axes are normalized to the image, as in VNObservation.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Line {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn gap_after(&self, upper: &Self) -> f64 {
        upper.y - (self.y + self.height)
    }

    pub fn starts_line(&self, upper: &Self, mean: f64) -> bool {
        let gap = self.gap_after(upper);
        let adaptive = (self.height + upper.height) / 2.0;
        // Swift's max(a, b) retains a when a is NaN. f64::max instead picks b.
        let threshold = if adaptive < mean { mean } else { adaptive } * 0.4;
        gap > 0.0 || gap.abs() <= threshold
    }
}

/// Split the page at wide vertical gaps, then split each band into up to two
/// columns unless a single observation straddles the center line.
pub fn bands(mut lines: Vec<Line>) -> Vec<Vec<Vec<Line>>> {
    if lines.is_empty() {
        return vec![];
    }
    let mean = lines.iter().map(|line| line.height).sum::<f64>() / lines.len() as f64;
    lines.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal));
    let mut sections = Vec::new();
    let mut band = Vec::new();
    for line in lines {
        if let Some(previous) = band.last()
            && line.gap_after(previous) / mean > 1.45
        {
            sections.push(columns(std::mem::take(&mut band)));
        }
        band.push(line);
    }
    sections.push(columns(band));
    sections
}

fn columns(lines: Vec<Line>) -> Vec<Vec<Line>> {
    if lines.iter().any(|line| line.x < 0.5 && line.right() > 0.5) {
        return vec![lines];
    }
    let (left, right): (Vec<_>, Vec<_>) = lines.into_iter().partition(|line| line.x < 0.5);
    [left, right]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect()
}

/// Counts computed after rejecting mid-sentence and wrapped prose patterns.
#[derive(Default)]
pub struct PoetryStatistics {
    pub end: i64,
    pub suffix: i64,
    pub unpunctuated: i64,
    pub words: i64,
    pub punctuation: i64,
    pub characters: i64,
    pub lines: i64,
}

impl PoetryStatistics {
    pub fn is_poetry(&self) -> bool {
        if self.lines <= 0 {
            return false;
        }
        let per_line = |n: i64| n as f64 / self.lines as f64;
        let words = per_line(self.words);
        let chars = per_line(self.characters);
        let punctuation = per_line(self.punctuation);
        let matches = |factor| words <= 7.0 * factor || chars <= 12.0 * factor;
        if chars < 2.0 || punctuation > 2.0 || !matches(2.0) {
            return false;
        }
        if matches(1.0) && punctuation <= 1.5 {
            return true;
        }
        let end = per_line(self.end);
        let suffix = per_line(self.suffix);
        let none = per_line(self.unpunctuated);
        matches(1.5)
            && (end >= 0.8
                || suffix >= 0.8
                || none >= 0.9
                || punctuation <= 0.1
                || (end == 0.0 && suffix < 0.2 && none > 0.8 && punctuation < 0.2))
    }
}
