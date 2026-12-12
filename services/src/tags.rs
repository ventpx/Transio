//! Provider-specific language tags supported by the original service implementations.

pub(super) fn baidu(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("cht"),
        "ja" => Some("jp"),
        "ko" => Some("kor"),
        "fr" => Some("fra"),
        "es" => Some("spa"),
        "pt-PT" => Some("pt"),
        "ar" => Some("ara"),
        "sv" => Some("swe"),
        "ro" => Some("rom"),
        "sk" => Some("slo"),
        "da" => Some("dan"),
        "fi" => Some("fin"),
        "bg" => Some("bul"),
        "et" => Some("est"),
        "vi" => Some("vie"),
        "ca" => Some("cat"),
        "pt" => Some("pot"),
        "lt" => Some("lit"),
        "lv" => Some("lav"),
        "uk" => Some("ukr"),
        "ms" => Some("msa"),
        "sl" => Some("slv"),
        "fa" => Some("per"),
        "hi" => Some("hin"),
        "te" => Some("tel"),
        "ta" => Some("tam"),
        "ur" => Some("urd"),
        "tl" => Some("fil"),
        "km" => Some("khm"),
        "bn" => Some("ben"),
        "my" => Some("bur"),
        "no" => Some("nor"),
        "sr" => Some("srp"),
        "hr" => Some("hrv"),
        "mn" => Some("mon"),
        "iw" => Some("heb"),
        "ka" => Some("geo"),
        "auto" | "en" | "it" | "de" | "ru" | "th" | "nl" | "hu" | "el" | "pl" | "cs" | "tr"
        | "id" | "lo" => Some(code),
        _ => None,
    }
}

pub(super) fn niutrans(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("cht"),
        "pt-PT" => Some("pt"),
        "pt" => Some("pt-BR"),
        "tl" => Some("fil"),
        "iw" => Some("he"),
        "ka" => Some("jy"),
        "auto" | "en" | "ja" | "ko" | "fr" | "es" | "ca" | "it" | "de" | "ru" | "ar" | "sv"
        | "ro" | "th" | "sk" | "nl" | "hu" | "el" | "da" | "fi" | "pl" | "cs" | "tr" | "lt"
        | "lv" | "uk" | "bg" | "id" | "ms" | "sl" | "et" | "vi" | "fa" | "hi" | "te" | "ta"
        | "ur" | "km" | "lo" | "bn" | "my" | "no" | "sr" | "hr" | "mn" => Some(code),
        _ => None,
    }
}

pub(super) fn caiyun(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("zh-Hant"),
        "pt-PT" => Some("pt"),
        "auto" | "en" | "ja" | "ko" | "de" | "es" | "fr" | "it" | "ru" | "tr" | "vi" => Some(code),
        _ => None,
    }
}

pub(super) fn doubao(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("zh-Hant"),
        "pt-PT" => Some("pt"),
        "no" => Some("nb"),
        "auto" | "en" | "ja" | "ko" | "de" | "fr" | "es" | "it" | "ru" | "th" | "vi" | "ar"
        | "cs" | "da" | "fi" | "hr" | "hu" | "id" | "ms" | "nl" | "pl" | "ro" | "sv" | "tr"
        | "uk" => Some(code),
        _ => None,
    }
}

pub(super) fn alibaba(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("zh"),
        "pt-PT" => Some("pt"),
        "tl" => Some("fil"),
        "hr" => Some("hbs"),
        "iw" => Some("he"),
        "auto" | "en" | "ja" | "ko" | "fr" | "es" | "ca" | "it" | "de" | "ru" | "ar" | "sv"
        | "ro" | "th" | "sk" | "nl" | "hu" | "el" | "da" | "fi" | "pl" | "cs" | "tr" | "lt"
        | "lv" | "bg" | "ms" | "sl" | "et" | "vi" | "fa" | "hi" | "te" | "ta" | "ur" | "km"
        | "lo" | "bn" | "my" | "no" | "mn" | "ka" => Some(code),
        _ => None,
    }
}

pub(super) fn volcano(code: &str) -> Option<&str> {
    match code {
        "zh-CN" => Some("zh"),
        "zh-TW" => Some("zh-Hant"),
        "iw" => Some("he"),
        "pt-PT" => Some("pt"),
        "vi" | "it" | "id" | "hi" | "en" | "es" | "uk" | "ur" | "tr" | "th" | "ta" | "te"
        | "sl" | "sk" | "sv" | "ja" | "no" | "my" | "bn" | "mn" | "ms" | "ro" | "lt" | "lv"
        | "lo" | "hr" | "cs" | "nl" | "ko" | "km" | "fi" | "fr" | "ru" | "de" | "da" | "fa"
        | "pl" | "bg" | "ar" | "et" | "sr" | "hu" | "ka" | "ug" => Some(code),
        _ => None,
    }
}

pub(super) fn microsoft(code: &str) -> Option<&str> {
    match code {
        "auto" => Some("auto-detect"),
        "zh-CN" => Some("zh-Hans"),
        "zh-TW" => Some("zh-Hant"),
        "tl" => Some("fil"),
        "no" => Some("nb"),
        "sr" => Some("sr-Cyrl"),
        "mn" => Some("mn-Mong"),
        "iw" => Some("he"),
        "en" | "ja" | "ko" | "fr" | "es" | "ca" | "pt-PT" | "pt" | "it" | "de" | "ru" | "ar"
        | "sv" | "ro" | "th" | "sk" | "nl" | "hu" | "el" | "da" | "fi" | "pl" | "cs" | "tr"
        | "lt" | "lv" | "uk" | "bg" | "id" | "ms" | "sl" | "et" | "vi" | "fa" | "hi" | "te"
        | "ta" | "ur" | "km" | "lo" | "bn" | "my" | "hr" | "ka" | "ug" => Some(code),
        _ => None,
    }
}
