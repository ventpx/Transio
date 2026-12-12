//! Language choices shared by the translation backends and the desktop client.
//! Codes mirror the source application's GoogleService+Language.swift.

pub const LANGUAGES: &[(&str, &str)] = &[
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("en", "English"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("ca", "Catalan"),
    ("pt-PT", "Portuguese (Portugal)"),
    ("pt", "Portuguese (Brazil)"),
    ("it", "Italian"),
    ("de", "German"),
    ("ru", "Russian"),
    ("ar", "Arabic"),
    ("sv", "Swedish"),
    ("ro", "Romanian"),
    ("th", "Thai"),
    ("sk", "Slovak"),
    ("nl", "Dutch"),
    ("hu", "Hungarian"),
    ("el", "Greek"),
    ("da", "Danish"),
    ("fi", "Finnish"),
    ("pl", "Polish"),
    ("cs", "Czech"),
    ("tr", "Turkish"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("uk", "Ukrainian"),
    ("bg", "Bulgarian"),
    ("id", "Indonesian"),
    ("ms", "Malay"),
    ("sl", "Slovenian"),
    ("et", "Estonian"),
    ("vi", "Vietnamese"),
    ("fa", "Persian"),
    ("hi", "Hindi"),
    ("te", "Telugu"),
    ("ta", "Tamil"),
    ("ur", "Urdu"),
    ("tl", "Filipino"),
    ("km", "Khmer"),
    ("lo", "Lao"),
    ("bn", "Bengali"),
    ("my", "Burmese"),
    ("no", "Norwegian"),
    ("sr", "Serbian"),
    ("hr", "Croatian"),
    ("mn", "Mongolian"),
    ("iw", "Hebrew"),
    ("ka", "Georgian"),
    ("ug", "Uyghur"),
];

pub(crate) fn language_name(code: &str) -> Option<&'static str> {
    LANGUAGES
        .iter()
        .find(|(tag, _)| *tag == code)
        .map(|(_, name)| *name)
}
