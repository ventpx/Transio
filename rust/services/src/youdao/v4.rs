//! The original app's version 4 English/Chinese word entry. Other language
//! pairs continue to use jsonapi's array-based sense format.
use super::*;
use crate::SimpleWord;
use unicode_segmentation::UnicodeSegmentation;

pub(super) async fn lookup(
    client: &Client,
    text: &str,
    pair: &str,
    target: &str,
) -> Result<Lookup, ServiceError> {
    let word = format!("{text}webdict");
    let time = (word.graphemes(true).count() % 10).to_string();
    let salt = md5::compute(word.as_bytes());
    let sign = format!(
        "{:x}",
        md5::compute(format!(
            "web{text}{time}Mk6hqtUp33DGGtoS63tTJbMUYjRrG1Lu{salt:x}"
        ))
    );
    let response: Value = request_json(
        client
            .post("https://dict.youdao.com/jsonapi_s?doctype=json&jsonversion=4")
            .form(&[
                ("q", text),
                ("le", "en"),
                ("client", "web"),
                ("t", &time),
                ("sign", &sign),
                ("keyfrom", "webdict"),
            ])
            .timeout(Duration::from_secs(15)),
    )
    .await?;
    parse(response, text, pair, target)
}

fn values<'a>(item: &'a Value, key: &'a str) -> impl Iterator<Item = String> + 'a {
    item.as_array()
        .into_iter()
        .flatten()
        .filter_map(move |r| r[key].as_str())
        .filter(|v| !v.trim().is_empty())
        .map(str::to_owned)
}

fn related(items: &Value) -> Vec<WordPart> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let means = entry["ws"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>();
            (!means.is_empty()).then(|| WordPart {
                part: entry["pos"].as_str().map(str::to_owned),
                means,
            })
        })
        .collect()
}

fn parse(
    mut response: Value,
    text: &str,
    pair: &str,
    target: &str,
) -> Result<Lookup, ServiceError> {
    let item = response.get_mut(pair).ok_or(ServiceError::NoTranslation)?;
    let raw_word = item
        .get_mut("word")
        .ok_or(ServiceError::NoTranslation)?
        .take();
    let word: Word = serde_json::from_value(raw_word).map_err(|_| ServiceError::Response)?;
    let tags = item["exam_type"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let mut entry = DictionaryEntry {
        tags,
        synonyms: related(&response["syno"]["synos"]),
        antonyms: related(&response["anto"]["antos"]),
        etymology: values(&response["etym"]["etyms"]["zh"], "value").next(),
        ..Default::default()
    };
    for phrase in response["phrs"]["phrs"].as_array().into_iter().flatten() {
        if let (Some(key), Some(value)) =
            (phrase["headword"].as_str(), phrase["translation"].as_str())
        {
            entry.collocation.push(WordPart {
                part: Some(key.to_owned()),
                means: vec![value.to_owned()],
            });
        }
    }
    if pair == "ce" {
        for tr in &word.trs {
            if let Some(key) = tr.text.as_deref().filter(|s| !s.is_empty()) {
                entry.simple_words.push(SimpleWord {
                    word: key.into(),
                    means: tr.tran.iter().cloned().collect(),
                });
            }
        }
    }
    for item in response["web_trans"]["web-translation"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(key) = item["key"].as_str() {
            let means: Vec<_> = values(&item["trans"], "value").collect();
            if !means.is_empty() {
                entry.simple_words.push(SimpleWord {
                    word: key.to_owned(),
                    means,
                });
            }
        }
    }
    super::render(entry, vec![word], text, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "Calls Youdao's live version 4 dictionary"]
    async fn live_v4_rich_lookup() {
        let client = crate::client().unwrap();
        let entry = lookup(&client, "book", "ec", "zh-CN")
            .await
            .unwrap()
            .dictionary_entry
            .unwrap();
        assert!(
            entry
                .parts
                .iter()
                .any(|part| part.means.iter().any(|s| s.contains('书')))
        );
        assert!(!entry.simple_words.is_empty());
        assert!(!entry.synonyms.is_empty());
        let entry = lookup(&client, "美", "ce", "en")
            .await
            .unwrap()
            .dictionary_entry
            .unwrap();
        assert!(entry.simple_words.iter().any(|word| word.word == "beauty"));
    }
}
