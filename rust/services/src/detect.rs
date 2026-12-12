//! Offline detection for query routing across all three desktop targets.

use unicode_script::{Script, UnicodeScript};

/// Returns a code from the application's language picker, or `None` for
/// text with no language signal. Short ASCII words use the original app's
/// preference for English when the statistical result is uncertain.
pub fn detect_language(text: &str) -> Option<&'static str> {
    // Pasting a book should cost the same as pasting its introductory page.
    let last = text.char_indices().nth(4096).map_or(text.len(), |(i, _)| i);
    let sample = &text[..last];
    let mut letters = 0;
    let (mut han, mut kana, mut hangul) = (0, 0, 0);
    for ch in sample.chars().filter(|ch| ch.is_alphabetic()) {
        letters += 1;
        match ch.script() {
            Script::Han => han += 1,
            Script::Hiragana | Script::Katakana => kana += 1,
            Script::Hangul => hangul += 1,
            _ => {}
        }
    }
    if letters == 0 {
        return None;
    }
    if (han + kana + hangul) * 2 >= letters {
        if kana > hangul {
            return Some("ja");
        }
        if hangul > 0 {
            return Some("ko");
        }
        // Han characters shared by both forms (e.g. 你好) have no variant
        // signal. Match the app's default Simplified Chinese choice.
        return Some(if zhconv::is_hans_confidence(sample) < 0.5 {
            "zh-TW"
        } else {
            "zh-CN"
        });
    }
    #[cfg(target_os = "macos")]
    if sample.split_whitespace().take(3).count() > 2
        && let Some(code) = easydict_platform::apple_language(sample)
        && crate::languages::language_name(code).is_some()
    {
        return Some(code);
    }
    let info = whatlang::detect(sample);
    let short_ascii = sample.is_ascii() && sample.split_whitespace().count() <= 2;
    if short_ascii && !info.as_ref().is_some_and(whatlang::Info::is_reliable) {
        return Some("en");
    }
    match info?.lang().code() {
        "eng" => Some("en"),
        "fra" => Some("fr"),
        "deu" => Some("de"),
        "spa" => Some("es"),
        "cat" => Some("ca"),
        "por" => Some("pt-PT"),
        "ita" => Some("it"),
        "rus" => Some("ru"),
        "ara" => Some("ar"),
        "swe" => Some("sv"),
        "ron" => Some("ro"),
        "tha" => Some("th"),
        "slk" => Some("sk"),
        "nld" => Some("nl"),
        "hun" => Some("hu"),
        "ell" => Some("el"),
        "dan" => Some("da"),
        "fin" => Some("fi"),
        "pol" => Some("pl"),
        "ces" => Some("cs"),
        "tur" => Some("tr"),
        "lit" => Some("lt"),
        "lav" => Some("lv"),
        "ukr" => Some("uk"),
        "bul" => Some("bg"),
        "ind" => Some("id"),
        "msa" => Some("ms"),
        "slv" => Some("sl"),
        "est" => Some("et"),
        "vie" => Some("vi"),
        "pes" => Some("fa"),
        "hin" => Some("hi"),
        "tel" => Some("te"),
        "tam" => Some("ta"),
        "urd" => Some("ur"),
        "tgl" => Some("tl"),
        "khm" => Some("km"),
        "lao" => Some("lo"),
        "ben" => Some("bn"),
        "mya" => Some("my"),
        "nob" => Some("no"),
        "srp" => Some("sr"),
        "hrv" => Some("hr"),
        "mon" => Some("mn"),
        "heb" => Some("iw"),
        "kat" => Some("ka"),
        "uig" => Some("ug"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_east_asian_scripts_and_uninformative_probes() {
        for (input, expected) in [
            ("hello", Some("en")),
            ("繁體中文翻譯", Some("zh-TW")),
            ("简体中文翻译", Some("zh-CN")),
            ("你好", Some("zh-CN")),
            ("東京です", Some("ja")),
            ("번역", Some("ko")),
            ("123 🙂", None),
        ] {
            assert_eq!(detect_language(input), expected, "{input}");
        }
    }
}

/// Optional second opinion. The default never sends text off-device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Detection {
    #[default]
    Local,
    Baidu,
    Google,
}

impl Detection {
    pub fn needs_check(self, local: &str, preferences: &[&str]) -> bool {
        self != Self::Local
            && !matches!(local, "en" | "zh-CN" | "zh-TW")
            && !preferences.contains(&local)
    }

    fn parse(self, data: &serde_json::Value) -> Option<&'static str> {
        let tag = match self {
            Self::Local => return None,
            Self::Baidu => data["lan"].as_str()?,
            Self::Google => data[8]
                .as_array()
                .and_then(|lists| lists.last())
                .and_then(|last| last[0].as_str())
                .or_else(|| data[2].as_str())?,
        };
        crate::LANGUAGES.iter().find_map(|(code, _)| {
            let expected = if self == Self::Baidu {
                crate::tags::baidu(code)?
            } else {
                code
            };
            expected.eq_ignore_ascii_case(tag).then_some(*code)
        })
    }

    /// Both original detection services use a short prefix. Bound UTF-16
    /// length without splitting a surrogate pair when converting from Rust.
    fn sample(text: &str) -> &str {
        let mut length = 0;
        for (offset, ch) in text.char_indices() {
            length += ch.len_utf16();
            if length > 73 {
                return &text[..offset];
            }
        }
        text
    }

    pub async fn detect(self, text: &str) -> Option<&'static str> {
        let sample = Self::sample(text.trim());
        if self == Self::Local || sample.is_empty() {
            return None;
        }
        let client = crate::client().ok()?;
        let request = match self {
            Self::Local => return None,
            Self::Baidu => client
                .post("https://fanyi.baidu.com/langdetect")
                .form(&[("query", sample)]),
            Self::Google => client
                .get("https://translate.google.com/translate_a/single")
                .query(&[
                    ("q", sample),
                    ("sl", "auto"),
                    ("tl", "en"),
                    ("dt", "t"),
                    ("ie", "UTF-8"),
                    ("client", "gtx"),
                ]),
        };
        let data = crate::request_json(request.timeout(std::time::Duration::from_secs(4)))
            .await
            .ok()?;
        self.parse(&data)
    }
}

#[cfg(test)]
mod optimization {
    use super::Detection::*;
    use serde_json::json;

    #[test]
    fn detection_is_opt_in_and_preserves_preferred_languages() {
        assert!(!Local.needs_check("fr", &[]));
        for mode in [Google, Baidu] {
            for code in ["en", "zh-CN", "zh-TW", "ko"] {
                assert!(!mode.needs_check(code, &["ko"]));
            }
            assert!(mode.needs_check("fr", &["ko"]));
        }
    }
    #[test]
    fn detection_normalizes_tags_and_limits_disclosure() {
        assert_eq!(Baidu.parse(&json!({"lan":"jp"})), Some("ja"));
        assert_eq!(Google.parse(&json!([null, null, "fr"])), Some("fr"));
        assert_eq!(
            Google.parse(&json!([
                null,
                null,
                "zh-CN",
                null,
                null,
                null,
                null,
                null,
                [["zh-TW"]]
            ])),
            Some("zh-TW")
        );
        assert_eq!(Google.parse(&json!([null, null, "unknown"])), None);
        assert_eq!(Baidu.parse(&json!({"error":1})), None);
        let input = format!("{}🌅text", "字".repeat(72));
        assert_eq!(super::Detection::sample(&input), "字".repeat(72));
    }
}
