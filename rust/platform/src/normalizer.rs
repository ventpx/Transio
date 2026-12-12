//! Shared text cleanup following OCRTextNormalizer, before appending decoded QR payloads.
use regex::{Captures, Regex};
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;

static PROTECTED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"https?://[^\s一-鿿,;:!?]+",
        r"\b[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[a-zA-Z]{2,}\b",
        r"\b[a-zA-Z0-9_.+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}\b",
        r"\w:[\\/][^\s一-鿿,.;:!?]+",
        r"\b[A-Za-z_]\w*\.[A-Za-z_]\w*\b",
        r"[a-zA-Z_]\w*\.[a-zA-Z_]\w*\(\)",
        r"[a-zA-Z0-9]\([^)]*\)",
        r"\d+(?:\.\d+)+",
        r"\.\.\.",
        r"(?m)^[ \t]*(?:\d+\.|[a-gA-G][.)）]|[ivxIVX]+\.)",
    ]
    .map(|p| Regex::new(p).unwrap())
    .into()
});

fn protect(text: &str) -> (String, Vec<&str>, String) {
    // Swift Anchor.wordBoundary uses Unicode word breaks, including mid-word dots and colons.
    let mut boundaries = vec![false; text.len() + 1];
    boundaries[text.len()] = true;
    for (offset, _) in text.split_word_bound_indices() {
        boundaries[offset] = true;
    }
    let mut spans = PROTECTED
        .iter()
        .flat_map(|re| {
            let whole_word = re.as_str().starts_with(r"\b");
            let edges = &boundaries;
            re.find_iter(text)
                .filter(move |m| !whole_word || (edges[m.start()] && edges[m.end()]))
                .map(|m| m.range())
        })
        .collect::<Vec<_>>();
    spans.sort_unstable_by_key(|s| s.start);
    let mut prefix = "〈PROTECTED_".to_owned();
    while text.contains(&prefix) {
        prefix.push('_')
    }
    let mut output = String::new();
    let mut values = Vec::new();
    let mut end = 0;
    let mut iter = spans.into_iter().peekable();
    while let Some(mut range) = iter.next() {
        while let Some(next) = iter.next_if(|s| s.start <= range.end) {
            range.end = range.end.max(next.end);
        }
        output.push_str(&text[end..range.start]);
        output.push_str(&format!("{prefix}{}〉", values.len()));
        end = range.end;
        values.push(&text[range]);
    }
    output.push_str(&text[end..]);
    (output, values, prefix)
}

pub fn normalize(text: &str, language: &str) -> String {
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]{2,}").unwrap());
    static NEWLINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());
    static INDENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]*\n[ \t]*").unwrap());
    static SINGLE_L: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bl([ \t.,:;!?]|'(?:ve|ll|m|d)|$)").unwrap());
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+([,.;:!?])").unwrap());
    static AFTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([,.;:!?])(\S)").unwrap());
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)+").unwrap());
    let (mut value, protected, prefix) = protect(text);
    let lang = language.split('-').next().unwrap_or_default();
    let east_asian = match lang {
        "auto" | "" => text.chars().any(|c| matches!(c,'一'..='鿿'|'ぁ'..='ヿ')),
        "zh" | "ja" | "lzh" => true,
        _ => false,
    };
    let pairs = ",.;:!?()".chars().zip("，。；：！？（）".chars());
    for (western, asian) in pairs {
        let (from, to) = if east_asian {
            (western, asian)
        } else {
            (asian, western)
        };
        value = value.replace(from, &to.to_string());
    }
    if !east_asian {
        value = value.replace(['【', '［'], "[").replace(['】', '］'], "]");
    }
    let value = value
        .replace(['⋅', '•', '‧', '∙', '⋄', '◦', '∘', '○', '●'], " · ")
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let value = NEWLINES.replace_all(&value, "\n\n");
    let value = INDENTS
        .replace_all(&value, "\n")
        .replace('´', "'")
        .replace(['—', '–', '―'], "-")
        .replace('…', "...");
    let value = SINGLE_L.replace_all(&value, "I$1");
    let mut value = SPACES.replace_all(&value, " ").into_owned();
    if !east_asian && !matches!(lang, "ko" | "th" | "lo" | "km" | "my") {
        let marker = format!("{prefix}ellipsis〉");
        value = BEFORE.replace_all(&value, "$1").replace("...", &marker);
        // Full-width punctuation and spaces before a dot can form new
        // numeric runs after the first pass over the original text.
        let dot = format!("{prefix}numberdot〉");
        let numbers = NUMBER.replace_all(&value, |caps: &Captures<'_>| {
            let m = caps.get(0).unwrap();
            if value[m.end()..]
                .strip_prefix('.')
                .is_some_and(|v| v.starts_with(|ch: char| ch.is_ascii_alphanumeric()))
            {
                m.as_str().to_owned()
            } else {
                m.as_str().replace('.', &dot)
            }
        });
        value = AFTER
            .replace_all(&numbers, "$1 $2")
            .replace(&marker, "...")
            .replace(&dot, ".");
    }
    if protected.is_empty() {
        return value;
    }
    static MARKERS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"〈PROTECTED_+(\d+)〉").unwrap());
    MARKERS
        .replace_all(&value, |caps: &Captures<'_>| {
            let original = &caps[0];
            if original.starts_with(&prefix)
                && let Some(s) = caps[1].parse::<usize>().ok().and_then(|i| protected.get(i))
            {
                return (*s).to_owned();
            }
            original.to_owned()
        })
        .into_owned()
}

#[test]
fn protect_numbers_formed_during_normalization() {
    for (raw, expected) in [
        ("3。14", "3.14"),
        ("1 .23", "1.23"),
        ("1。2。3。4", "1.2.3.4"),
    ] {
        assert_eq!(normalize(raw, "en"), expected);
    }
}
