use crate::{
    DictionaryEntry, Exchange, Phonetic, ServiceError, Translation as Lookup, WordPart,
    request_json,
};
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

/// The public dictionary returns a separate record for each direction (such as
/// `ce` for Chinese → English), even when both languages share a written word.
pub(super) async fn lookup(
    client: &Client,
    text: &str,
    source: &str,
    target: &str,
) -> Result<Lookup, ServiceError> {
    let target_is_chinese = matches!(target, "zh-CN" | "zh-TW");
    let foreign = match (source, target_is_chinese) {
        ("auto", true) if text.chars().any(|ch| matches!(ch, '\u{3040}'..='\u{30ff}')) => "ja",
        ("auto", true) if text.chars().any(|ch| matches!(ch, '\u{ac00}'..='\u{d7af}')) => "ko",
        ("auto", true) => "en",
        (source, true) => source,
        ("auto" | "zh-CN" | "zh-TW", false) => target,
        _ => "",
    };
    let pair = match (foreign, target_is_chinese) {
        ("en", true) => "ec",
        ("en", false) => "ce",
        ("fr", true) => "fc",
        ("fr", false) => "cf",
        ("ja", true) => "jc",
        ("ja", false) => "cj",
        ("ko", true) => "kc",
        ("ko", false) => "ck",
        _ => {
            return Err(ServiceError::Invalid(
                "Youdao Dictionary supports Chinese paired with English, Japanese, French or Korean.",
            ));
        }
    };
    let dictionaries = serde_json::json!({"count": 20, "dicts": [[pair]]}).to_string();
    let request = client
        .get("https://dict.youdao.com/jsonapi")
        .query(&[
            ("q", text),
            ("le", foreign),
            ("dicts", dictionaries.as_str()),
        ])
        .timeout(Duration::from_secs(15));
    let mut response: std::collections::HashMap<String, Value> = request_json(request).await?;
    let value = response.remove(pair).ok_or(ServiceError::NoTranslation)?;
    let dictionary: Dictionary =
        serde_json::from_value(value).map_err(|_| ServiceError::Response)?;
    let mut entry = DictionaryEntry {
        tags: dictionary.exam_type,
        ..Default::default()
    };
    let mut definitions = Vec::new();
    for word in dictionary.word {
        for (accent, voice, value) in [("us", "2", word.usphone), ("uk", "1", word.ukphone)] {
            if let Some(value) = value.filter(|s| !s.is_empty()) {
                let url = reqwest::Url::parse_with_params(
                    "https://dict.youdao.com/dictvoice",
                    &[("audio", text), ("type", voice)],
                )
                .map_err(|_| ServiceError::Response)?;
                entry.phonetics.push(Phonetic {
                    word: text.to_owned(),
                    language: "English",
                    value,
                    accent,
                    speak_url: url.into(),
                });
            }
        }
        for form in word.wfs.into_iter().flatten().filter_map(|f| f.wf) {
            let words = form
                .value
                .split('或')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            entry.exchanges.push(Exchange {
                name: form.name,
                words,
            });
        }
        for sense in word.trs {
            let translations: Vec<String> = sense
                .tr
                .into_iter()
                .filter_map(|translation| translation.l)
                .filter_map(|line| line.i)
                .map(|parts| {
                    parts
                        .into_iter()
                        .filter_map(Fragment::text)
                        .collect::<String>()
                })
                .filter(|text| !text.trim().is_empty())
                .collect();
            if !translations.is_empty() {
                let text = translations.join("；");
                entry.parts.push(WordPart {
                    part: sense.pos.clone(),
                    means: translations,
                });
                let definition = match sense.pos {
                    Some(pos) if !pos.is_empty() => format!("{pos} {text}"),
                    _ => text,
                };
                definitions.push(definition);
            }
        }
    }
    if definitions.is_empty() {
        return Err(ServiceError::NoTranslation);
    }
    let mut result = definitions.join("\n");
    if target == "zh-TW" {
        result = zhconv::zhconv(&result, zhconv::Variant::ZhHant);
        for part in &mut entry.parts {
            for meaning in &mut part.means {
                *meaning = zhconv::zhconv(meaning, zhconv::Variant::ZhHant);
            }
        }
    }
    Ok(Lookup {
        text: result,
        dictionary_entry: Some(entry),
    })
}

#[derive(Deserialize)]
struct Dictionary {
    #[serde(default)]
    exam_type: Vec<String>,
    word: Vec<Word>,
}
#[derive(Deserialize)]
struct Word {
    usphone: Option<String>,
    ukphone: Option<String>,
    wfs: Option<Vec<Form>>,
    #[serde(default)]
    trs: Vec<Sense>,
}
#[derive(Deserialize)]
struct Sense {
    pos: Option<String>,
    #[serde(default)]
    tr: Vec<Translation>,
}
#[derive(Deserialize)]
struct Translation {
    l: Option<Line>,
}
#[derive(Deserialize)]
struct Line {
    i: Option<Vec<Fragment>>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Fragment {
    Text(String),
    Link {
        #[serde(rename = "#text")]
        text: Option<String>,
    },
}
impl Fragment {
    fn text(self) -> Option<String> {
        match self {
            Self::Text(value) => Some(value),
            Self::Link { text } => text,
        }
    }
}

#[derive(Deserialize)]
struct Form {
    wf: Option<WordForm>,
}
#[derive(Deserialize)]
struct WordForm {
    name: String,
    value: String,
}

/// NetEase Youdao Cloud's documented v3 application authentication.
pub(super) async fn cloud_translation(
    client: &Client,
    account: &str,
    key: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String, ServiceError> {
    let salt = uuid::Uuid::new_v4().to_string();
    let time = chrono::Utc::now().timestamp().to_string();
    let signature = cloud_signature(account, key, text, &salt, &time);
    let params = [
        ("q", text),
        ("from", cloud_tag(from)?),
        ("to", cloud_tag(to)?),
        ("appKey", account),
        ("salt", &salt),
        ("curtime", &time),
        ("sign", &signature),
        ("signType", "v3"),
        ("strict", "true"),
    ];
    let response: Value = request_json(
        client
            .post("https://openapi.youdao.com/api")
            .form(&params)
            .timeout(Duration::from_secs(15)),
    )
    .await?;
    if response["errorCode"].as_str() != Some("0") {
        return Err(crate::official::rejected(&response["errorCode"]));
    }
    response["translation"]
        .as_array()
        .ok_or(ServiceError::Response)?
        .iter()
        .map(|line| line.as_str().ok_or(ServiceError::Response))
        .collect::<Result<Vec<_>, _>>()
        .map(|lines| lines.join("\n"))
}

fn cloud_tag(tag: &str) -> Result<&str, ServiceError> {
    match tag {
        "zh-CN" => Ok("zh-CHS"),
        "zh-TW" => Ok("zh-CHT"),
        "iw" => Ok("he"),
        "pt-PT" => Ok("pt"),
        "sr" => Ok("sr-Cyrl"),
        "ug" => Err(ServiceError::Invalid(
            "Youdao Cloud does not support Uyghur.",
        )),
        other => Ok(other),
    }
}

fn cloud_signature(account: &str, key: &str, text: &str, salt: &str, time: &str) -> String {
    use sha2::{Digest, Sha256};
    let length = text.chars().count();
    let input = if length <= 20 {
        text.to_owned()
    } else {
        let start: String = text.chars().take(10).collect();
        let end: String = text.chars().skip(length - 10).collect();
        format!("{start}{length}{end}")
    };
    let mut hash = Sha256::new();
    for part in [account, &input, salt, time, key] {
        hash.update(part.as_bytes());
    }
    hex::encode(hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloud_v3_counts_unicode_characters_before_hashing() {
        assert_eq!(
            cloud_signature(
                "fixture",
                "example",
                "一二三四五六七八九十🙂ABCDE日本語１２３",
                "0",
                "1"
            ),
            "73872d38054f4ead07b617d555a37a39e4ada039b3734b3f8341a92e74d7db9f"
        );
    }
}
