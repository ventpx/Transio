//! Natural Language detection follows AppleLanguageMapper's supported tags and base priors.
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSArray, NSDictionary, NSLocale, NSNumber, NSString};
use objc2_natural_language::NLLanguageRecognizer;

const HINTS: &[(&str, f64)] = &[
    ("en", 2.0),
    ("zh-Hans", 1.5),
    ("zh-Hant", 1.0),
    ("ja", 0.8),
    ("ko", 0.7),
    ("fr", 0.8),
    ("es", 0.8),
    ("it", 0.6),
    ("pt", 0.7),
    ("de", 0.6),
    ("nl", 0.4),
    ("ru", 0.8),
    ("pl", 0.4),
    ("cs", 0.3),
    ("tr", 0.08),
    ("ca", 0.1),
    ("ar", 0.3),
    ("fa", 0.2),
    ("th", 0.3),
    ("vi", 0.25),
    ("hi", 0.2),
    ("sv", 0.15),
    ("da", 0.15),
    ("nb", 0.15),
    ("fi", 0.1),
    ("uk", 0.3),
    ("bg", 0.15),
    ("ro", 0.2),
    ("hu", 0.05),
    ("el", 0.2),
    ("sk", 0.05),
    ("hr", 0.1),
    ("id", 0.1),
    ("ms", 0.08),
    ("te", 0.05),
    ("ta", 0.05),
    ("ur", 0.05),
    ("km", 0.05),
    ("lo", 0.05),
    ("bn", 0.05),
    ("my", 0.05),
    ("mn", 0.05),
    ("he", 0.05),
    ("ka", 0.05),
];

/// Return a language picker tag for this sample. A separate recognizer per call keeps
/// concurrent HTTP and desktop lookups independent. No query text leaves this machine.
pub fn apple_language(text: &str) -> Option<&'static str> {
    if !text.chars().any(char::is_alphabetic) {
        return None;
    }
    autoreleasepool(|_| {
        let preferred = NSLocale::preferredLanguages()
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        let tags = HINTS
            .iter()
            .map(|(tag, _)| NSString::from_str(tag))
            .collect::<Vec<_>>();
        let weights = HINTS
            .iter()
            .map(|&(tag, base)| {
                let known = preferred
                    .iter()
                    .any(|s| s == tag || s.strip_prefix(tag).is_some_and(|v| v.starts_with('-')));
                let boost = if !known {
                    0.0
                } else if base >= 2.0 {
                    1.5
                } else {
                    1.0
                };
                NSNumber::numberWithDouble(base + boost)
            })
            .collect::<Vec<_>>();
        let keys = tags.iter().map(|s| &**s).collect::<Vec<_>>();
        let hints = NSDictionary::from_retained_objects(&keys, &weights);
        // SAFETY: A new recognizer is used on this thread only. Its options contain
        // NSString language tags and NSNumber weights, both copied by the setters.
        let detected = unsafe {
            let recognizer = NLLanguageRecognizer::new();
            recognizer.setLanguageConstraints(&NSArray::from_slice(&keys));
            recognizer.setLanguageHints(&hints);
            recognizer.processString(&NSString::from_str(text));
            recognizer.dominantLanguage()?.to_string()
        };
        match detected.as_str() {
            "zh-Hans" => Some("zh-CN"),
            "zh-Hant" => Some("zh-TW"),
            "nb" => Some("no"),
            "he" => Some("iw"),
            "pt" => Some("pt-PT"),
            _ => HINTS
                .iter()
                .find(|(tag, _)| *tag == detected)
                .map(|(tag, _)| *tag),
        }
    })
}
