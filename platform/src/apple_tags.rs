//! AppleLanguageMapper. Keep the picker tag separate from the shortcut locale and
//! Vision priority. Classical Chinese has its own position despite sharing zh-Hans.
const VISION: &[(&str, &str)] = &[
    ("en", "en-US"),
    ("zh-CN", "zh-Hans"),
    ("zh-TW", "zh-Hant"),
    ("lzh", "zh-Hans"),
    ("ja", "ja-JP"),
    ("ko", "ko-KR"),
    ("fr", "fr-FR"),
    ("es", "es-ES"),
    ("pt-PT", "pt-BR"),
    ("it", "it-IT"),
    ("de", "de-DE"),
    ("ru", "ru-RU"),
    ("uk", "uk-UA"),
    ("th", "th-TH"),
    ("vi", "vi-VN"),
    ("ar", "ar-SA"),
];
const ADDITIONAL: &[(&str, &str)] = &[
    ("tr", "tr-TR"),
    ("id", "id-ID"),
    ("cs", "cs-CZ"),
    ("da", "da-DK"),
    ("nl", "nl-NL"),
    ("no", "no-NO"),
    ("ms", "ms-MY"),
    ("pl", "pl-PL"),
    ("ro", "ro-RO"),
    ("sv", "sv-SE"),
];

pub fn vision(tag: &str, preferences: &[String], modern: bool) -> Vec<&'static str> {
    let mut order = VISION.to_vec();
    if modern {
        order.extend_from_slice(ADDITIONAL);
    }
    for preferred in preferences.iter().rev().map(String::as_str).chain([tag]) {
        if let Some(index) = order.iter().position(|(code, _)| *code == preferred) {
            order[..=index].rotate_right(1);
        }
    }
    order.into_iter().map(|(_, vision)| vision).collect()
}

pub fn shortcut(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "auto" => "auto",
        "zh-CN" => "zh_CN",
        "zh-TW" => "zh_TW",
        "en" => "en_US",
        "ja" => "ja_JP",
        "ko" => "ko_KR",
        "fr" => "fr_FR",
        "es" => "es_ES",
        "pt" | "pt-PT" => "pt_BR",
        "it" => "it_IT",
        "de" => "de_DE",
        "ru" => "ru_RU",
        "ar" => "ar_AE",
        "th" => "th_TH",
        "pl" => "pl_PL",
        "tr" => "tr_TR",
        "id" => "id_ID",
        "vi" => "vi_VN",
        "nl" => "nl_NL",
        "uk" => "uk_UA",
        "hi" => "hi_IN",
        _ => return None,
    })
}
