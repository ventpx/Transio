use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// English headword variants in the same search order as MDictInflection.
pub fn inflected_forms(word: &str) -> Vec<String> {
    let word = word.trim();
    if word.graphemes(true).take(3).count() < 3 {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    let mut push = |value: String| {
        if !value.is_empty()
            && value != word
            && !candidates.iter().any(|s: &String| s.nfc().eq(value.nfc()))
        {
            candidates.push(value);
        }
    };
    for (suffix, replacement) in [("ies", "y"), ("es", ""), ("s", ""), ("ied", "y")] {
        if let Some(base) = word.strip_suffix(suffix)
            && !(suffix == "s" && word.ends_with("ss"))
        {
            push(format!("{base}{replacement}"));
        }
    }
    for suffix in ["ing", "ed", "ier", "iest", "er", "est"] {
        if let Some(base) = word.strip_suffix(suffix) {
            if matches!(suffix, "ier" | "iest") {
                push(format!("{base}y"));
                continue;
            }
            push(base.to_owned());
            push(format!("{base}e"));
            let mut letters = base.grapheme_indices(true).rev();
            if let (Some((i, last)), Some((_, previous))) = (letters.next(), letters.next())
                && last.nfc().eq(previous.nfc())
                && !matches!(last, "a" | "e" | "i" | "o" | "u")
            {
                push(base[..i].to_owned());
            }
        }
    }
    candidates
}
