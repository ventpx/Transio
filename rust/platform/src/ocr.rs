//! Rebuild reading order from text boxes before normalizing punctuation or adding QR data.
use crate::ocr_geometry::{Line, PoetryStatistics, bands};
use regex::Regex;
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn east_asian(c: char) -> bool {
    matches!(c, '㐀'..='鿿' | 'ぁ'..='ヿ' | '가'..='힣' | '𠀀'..='𱍏')
}

fn requires_spaces(language: &str, sample: &str) -> bool {
    match language.split('-').next().unwrap_or_default() {
        "auto" | "" => !sample.chars().any(east_asian),
        "zh" | "ja" | "ko" | "lzh" | "th" | "lo" | "km" | "my" => false,
        _ => true,
    }
}

fn end(c: char) -> bool {
    ".。?？!！;:：…".contains(c)
}

fn list(text: &str) -> bool {
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[•·‧∙●○]|[-–—*]\s|(?:[0-9]+|[a-gA-G]|[ivxIVX]+)[.)）]\s|[（(][0-9一二三四五六七八九十]+[)）])").unwrap()
    });
    PREFIX.is_match(text)
}

fn count(text: &str) -> usize {
    text.graphemes(true).count()
}

// Estimate free space in the same units as the first word on the next line.
fn full(upper: &Line, lower: &Line, right: f64, spaced: bool) -> bool {
    let available = (right - upper.right()) * count(&upper.text) as f64 / upper.width;
    let needed = if spaced {
        lower
            .text
            .unicode_words()
            .next()
            .map_or(12.0, |word| count(word) as f64 + 3.0)
    } else if upper.text.ends_with(end) {
        1.6
    } else {
        2.3
    };
    available < needed
}

fn poetry(lines: &[Line], spaced: bool, right: f64) -> bool {
    static PUNCT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\.\.\.|[\p{P}&&[^《》•·#—\-]]").unwrap());
    static SENTENCE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[。！？.!?;:…][^\p{L}]*\p{Lu}").unwrap());
    if lines.len() < 2 {
        return false;
    }
    let mut stats = PoetryStatistics::default();
    for (index, line) in lines.iter().enumerate() {
        let text = &line.text;
        if SENTENCE.is_match(text) {
            return false;
        }
        if index > 0 {
            let prev = &lines[index - 1];
            if full(prev, line, right, spaced)
                && !prev.text.ends_with(end)
                && ((text.ends_with(end)
                    && (prev.text.starts_with(char::is_uppercase)
                        || prev.text.starts_with(char::is_lowercase)
                        || count(&prev.text) > 18))
                    || (list(&prev.text) && text.starts_with(char::is_lowercase)))
            {
                return false;
            }
        }
        let mut punctuation = PUNCT.find_iter(text).peekable();
        stats.unpunctuated += i64::from(punctuation.peek().is_none());
        let mut n = 0;
        for symbol in punctuation {
            if symbol.end() == text.len() {
                stats.suffix += 1;
            }
            n += 1;
        }
        stats.lines += 1;
        stats.characters += count(text) as i64 - n;
        stats.words += text.unicode_words().count() as i64;
        stats.punctuation += n;
        stats.end += i64::from(text.ends_with(end));
    }
    stats.is_poetry()
}

#[cfg(target_os = "macos")]
fn joined_word_is_valid(word: &str) -> bool {
    use objc2_app_kit::NSSpellChecker;
    use objc2_foundation::NSString;
    objc2::rc::autoreleasepool(|_| {
        NSSpellChecker::sharedSpellChecker()
            .checkSpellingOfString_startingAt(&NSString::from_str(word), 0)
            .length
            == 0
    })
}

#[cfg(not(target_os = "macos"))]
fn joined_word_is_valid(word: &str) -> bool {
    // No system spelling service on this target. Leave compounds intact.
    word.chars().all(char::is_alphabetic)
}

fn join_dash(output: &mut String, next: &str) -> bool {
    if output.ends_with(" -") || next.starts_with("- ") {
        output.push(' ');
        return true;
    }
    if output.ends_with(['-', '–', '—']) {
        if let Some(before) = output.strip_suffix('-')
            && let Some(prefix) = before.split_whitespace().next_back()
            && prefix.chars().all(char::is_alphabetic)
            && next.starts_with(char::is_lowercase)
            && let Some(suffix) = next.split_whitespace().next()
            && joined_word_is_valid(&format!("{prefix}{}", suffix.trim_end_matches(end)))
        {
            output.pop();
        }
        return true;
    }
    next.starts_with('-')
}

fn section(lines: &mut [Line], spaced: bool) -> String {
    let right = lines.iter().map(Line::right).fold(0.0, f64::max);
    let mean = lines.iter().map(|l| l.height).sum::<f64>() / lines.len() as f64;
    // Reading order inside one column. Sorting each row separately avoids an
    // asymmetric sort comparator when two boxes have slightly different baselines.
    let mut start = 0;
    for next in 1..=lines.len() {
        if next == lines.len() || lines[next].starts_line(&lines[start], 0.0) {
            lines[start..next].sort_by(|a, b| a.x.total_cmp(&b.x));
            start = next;
        }
    }
    let verse = poetry(lines, spaced, right);
    let mut output = lines[0].text.clone();
    for pair in lines.windows(2) {
        let (upper, lower) = (&pair[0], &pair[1]);
        let long = full(upper, lower, right, spaced);
        let char_width = upper.width / count(&upper.text).max(1) as f64;
        let big_indent = (lower.x - upper.x).abs() > 1.8 * char_width;
        let big_font_change =
            upper.height.max(lower.height) > 1.55 * upper.height.min(lower.height);
        let paragraph = lower.gap_after(upper) > mean || big_font_change || (big_indent && !long);
        let separator = if !lower.starts_line(upper, mean) {
            " "
        } else if spaced && long && join_dash(&mut output, &lower.text) {
            ""
        } else if paragraph {
            "\n\n"
        } else if verse || list(&lower.text) || !long {
            "\n"
        } else if spaced {
            " "
        } else {
            ""
        };
        output.push_str(separator);
        output.push_str(&lower.text);
    }
    output
}

/// Vertical CJK columns read downwards and right to left. Some engines report
/// one box per column while others emit a separate observation for each glyph.
fn vertical(lines: &mut [Line]) -> String {
    lines.sort_by(|a, b| b.x.total_cmp(&a.x));
    let mut output = Vec::new();
    let mut start = 0;
    for i in 1..=lines.len() {
        if i == lines.len() || lines[start].x - lines[i].x > lines[start].width * 0.6 {
            lines[start..i].sort_by(|a, b| b.y.total_cmp(&a.y));
            output.push(
                lines[start..i]
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<String>(),
            );
            start = i;
        }
    }
    output.join("\n")
}

pub(crate) fn assemble(mut lines: Vec<Line>, language: &str, merge: bool) -> String {
    lines.retain(|line| !line.text.trim().is_empty());
    if !merge || lines.len() < 2 {
        return lines
            .into_iter()
            .map(|line| line.text)
            .collect::<Vec<_>>()
            .join("\n");
    }
    let vertical_cjk = lines.iter().all(|line| {
        (line.text.chars().any(east_asian) || line.text.ends_with(end))
            && (line.height > 1.6 * line.width || count(&line.text) == 1)
    }) && lines.iter().any(|line| line.text.chars().any(east_asian))
        && lines.iter().any(|line| {
            (line.y - lines[0].y).abs() > lines[0].height * 0.6 || line.height > 1.6 * line.width
        });
    if vertical_cjk {
        return vertical(&mut lines);
    }
    let mut output = Vec::new();
    for band in bands(lines) {
        let mut joined = String::new();
        let mut previous: Option<(Line, f64)> = None;
        for mut column in band {
            let sample = column
                .iter()
                .max_by_key(|l| l.text.len())
                .map_or("", |l| &l.text);
            let spaced = requires_spaces(language, sample);
            let text = section(&mut column, spaced);
            if let Some((last, right)) = previous.take() {
                let long = full(&last, &column[0], right, spaced);
                if !(spaced && long && join_dash(&mut joined, &text)) {
                    if !long || last.text.ends_with(end) || count(&last.text) < 12 {
                        joined.push_str("\n\n");
                    } else if spaced {
                        joined.push(' ');
                    }
                }
            }
            joined.push_str(&text);
            let right = column.iter().map(Line::right).fold(0.0, f64::max);
            previous = column.pop().map(|line| (line, right));
        }
        output.push(joined);
    }
    output.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(text: &str, x: f64, y: f64, width: f64) -> Line {
        Line {
            text: text.to_owned(),
            x,
            y,
            width,
            height: 0.05,
        }
    }

    #[test]
    fn reads_title_then_entire_columns_and_preserves_list_breaks() {
        let lines = vec![
            line("Heading", 0.1, 0.9, 0.8),
            line("3. Three", 0.6, 0.6, 0.3),
            line("1. One", 0.1, 0.6, 0.3),
            line("4. Four", 0.6, 0.5, 0.3),
            line("2. Two", 0.1, 0.5, 0.3),
        ];
        assert_eq!(
            assemble(lines, "en", true),
            "Heading\n\n1. One\n2. Two\n\n3. Three\n4. Four"
        );
    }

    #[test]
    fn keeps_verse_lines_and_joins_vertical_characters_in_reading_order() {
        let verse = vec![
            line("床前明月光，", 0.1, 0.7, 0.8),
            line("疑是地上霜。", 0.1, 0.62, 0.8),
        ];
        assert_eq!(assemble(verse, "zh-CN", true), "床前明月光，\n疑是地上霜。");
        let columns = vec![
            line("西", 0.2, 0.8, 0.05),
            line("东", 0.6, 0.8, 0.05),
            line("风", 0.2, 0.74, 0.05),
            line("海", 0.6, 0.74, 0.05),
        ];
        assert_eq!(assemble(columns, "auto", true), "东海\n西风");
    }

    #[test]
    fn distinguishes_wrapping_prose_from_enumerated_lines() {
        let lines = vec![
            line("Apply computer vision algorithms to", 0.1, 0.75, 0.8),
            line("perform a variety of tasks on input", 0.1, 0.69, 0.8),
            line("images and videos.", 0.1, 0.63, 0.4),
        ];
        assert_eq!(
            assemble(lines, "en", true),
            "Apply computer vision algorithms to perform a variety of tasks on input images and videos."
        );
    }
}
