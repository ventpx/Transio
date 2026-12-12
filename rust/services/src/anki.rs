//! AnkiConnect v6. A note is sent only from a result's explicit add action.
use crate::{
    DictionaryEntry,
    anki_template::{escape, render},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub endpoint: String,
    pub deck: String,
    pub model: String,
    pub fields: Vec<(String, String)>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:8765".into(),
            deck: "Default".into(),
            model: "Basic".into(),
            fields: vec![
                ("Front".into(), "{Word}".into()),
                ("Back".into(), "{FullResult}".into()),
            ],
        }
    }
}

fn part_lines(parts: &[crate::WordPart]) -> impl Iterator<Item = String> + '_ {
    parts.iter().flat_map(|part| {
        part.means
            .iter()
            .map(|v| v.trim())
            .filter(|s| !s.is_empty())
            .map(|v| {
                format!("{} {v}", part.part.as_deref().unwrap_or("").trim())
                    .trim()
                    .to_owned()
            })
    })
}

impl Settings {
    /// Render fields in the editor's order without contacting Anki.
    pub fn preview(
        &self,
        word: &str,
        result: &str,
        dictionary: bool,
        entry: Option<&DictionaryEntry>,
    ) -> Vec<(String, String)> {
        let phonetic = entry
            .map(|e| {
                e.phonetics
                    .iter()
                    .filter(|p| !p.value.trim().is_empty())
                    .map(|p| {
                        format!("{} /{}/", p.accent, p.value.trim())
                            .trim()
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let exchange = entry
            .map(|e| {
                e.exchanges
                    .iter()
                    .filter_map(|e| {
                        let words = e
                            .words
                            .iter()
                            .map(|v| v.trim())
                            .filter(|v| !v.is_empty())
                            .collect::<Vec<_>>()
                            .join(", ");
                        if words.is_empty() {
                            None
                        } else if e.name.trim().is_empty() {
                            Some(words)
                        } else {
                            Some(format!("{}: {words}", e.name.trim()))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let mut definition = Vec::new();
        let mut related = Vec::new();
        let mut etymology = "";
        if let Some(entry) = entry {
            definition.extend(part_lines(&entry.parts));
            for item in &entry.simple_words {
                let key = item.word.trim();
                let meaning = item.means.join("; ");
                definition.push(if key.is_empty() {
                    meaning
                } else {
                    format!("{key}: {meaning}")
                });
            }
            etymology = entry.etymology.as_deref().unwrap_or("").trim();
            for (title, parts) in [
                ("Synonyms", &entry.synonyms),
                ("Antonyms", &entry.antonyms),
                ("Collocation", &entry.collocation),
            ] {
                if !parts.is_empty() {
                    related.push(title.to_string());
                    related.extend(part_lines(parts));
                }
            }
        }
        let definition = definition.join("\n");
        let related = related.join("\n");
        let result = result.trim();
        let summary = [
            phonetic.as_str(),
            definition.as_str(),
            exchange.as_str(),
            etymology,
            related.as_str(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        let full =
            if summary.is_empty() || result.is_empty() || summary == result || definition == result
            {
                if summary.is_empty() {
                    result.to_owned()
                } else {
                    summary
                }
            } else {
                format!("{summary}\n\n{result}")
            };
        let text = if dictionary { result } else { "" };
        let html = escape(text);
        let values = [
            ("Word", word.trim()),
            ("FullResult", &full),
            ("Phonetic", &phonetic),
            ("Definition", &definition),
            ("Translation", result),
            ("DictionaryText", text),
            ("DictionaryHTML", &html),
            ("Exchange", &exchange),
            ("Related", &related),
            ("Etymology", etymology),
        ];
        self.fields
            .iter()
            .map(|(name, template)| (name.trim().to_owned(), render(template, &values)))
            .collect()
    }

    pub fn note(
        &self,
        word: &str,
        result: &str,
        dictionary: bool,
        entry: Option<&DictionaryEntry>,
    ) -> Result<Value, String> {
        if self.fields.iter().any(|(_, t)| t.trim().is_empty()) {
            return Err("Anki field templates must be nonempty.".into());
        }
        let mut fields = serde_json::Map::new();
        for (key, value) in self.preview(word, result, dictionary, entry) {
            if key.is_empty() || fields.insert(key, Value::String(value)).is_some() {
                return Err("Anki field names must be unique and nonempty.".into());
            }
        }
        if self.model.trim().is_empty() || self.deck.trim().is_empty() || fields.is_empty() {
            return Err("Provide an Anki deck, note type and fields.".into());
        }
        Ok(
            json!({"deckName": self.deck.trim(), "modelName": self.model.trim(), "fields":fields, "tags":["easydict"],"options":{"allowDuplicate":false}}),
        )
    }
}

/// Read-only AnkiConnect actions used by the preferences window.
#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub decks: Vec<String>,
    pub models: Vec<String>,
    pub fields: Vec<String>,
}

pub async fn metadata(endpoint: &str, model: &str) -> Result<Metadata, String> {
    let names = |result| {
        serde_json::from_value::<Vec<String>>(result)
            .map_err(|_| "Invalid AnkiConnect list.".to_owned())
    };
    let (decks, models) = tokio::try_join!(
        call(endpoint, "deckNames", json!({})),
        call(endpoint, "modelNames", json!({}))
    )?;
    let models = names(models)?;
    let model = model.trim();
    let fields = if models.iter().any(|s| s == model) {
        names(call(endpoint, "modelFieldNames", json!({"modelName":model})).await?)?
    } else {
        Vec::new()
    };
    Ok(Metadata {
        decks: names(decks)?,
        models,
        fields,
    })
}

async fn call(endpoint: &str, action: &str, params: Value) -> Result<Value, String> {
    let url = crate::endpoint_url(endpoint).map_err(|e| e.to_string())?;
    let response = crate::client()
        .map_err(|e| e.to_string())?
        .post(url)
        .timeout(Duration::from_secs(10))
        .json(&json!({"action":action,"version":6,"params":params}))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?;
    let body: Value = response
        .json()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if let Some(error) = body["error"].as_str() {
        return Err(error.into());
    }
    if body.get("error").is_none_or(|v| !v.is_null()) {
        return Err("Invalid AnkiConnect error response.".into());
    }
    Ok(body["result"].clone())
}

pub async fn add_note(endpoint: &str, note: Value) -> Result<(), String> {
    if !call(endpoint, "addNote", json!({"note":note}))
        .await?
        .is_u64()
    {
        return Err("Invalid AnkiConnect response.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn note_fields_escape_content_and_keep_template_html() {
        let mut config = Settings::default();
        config.fields[1].1 = "<p>{translation}</p> {Other}".into();
        let note = config.note("A&B", "x\r\n<y>", false, None).unwrap();
        assert_eq!(note["fields"]["Front"], "A&amp;B");
        assert_eq!(note["fields"]["Back"], "<p>x<br>&lt;y&gt;</p> {Other}");
        assert_eq!(note["options"]["allowDuplicate"], false);
        config.fields[1].0 = "Front".into();
        assert!(config.note("word", "result", false, None).is_err());
    }

    #[test]
    fn preview_preserves_field_order_and_matches_submitted_values() {
        let config = Settings {
            fields: vec![
                ("Reverse".into(), "{Definition} {Related}".into()),
                ("HTML".into(), "<p>{DictionaryHTML}</p>".into()),
                ("Forward".into(), "{Word} {Etymology}".into()),
            ],
            ..Default::default()
        };
        let entry = DictionaryEntry {
            simple_words: vec![crate::SimpleWord {
                word: "book".into(),
                means: vec!["书".into(), "预订".into()],
            }],
            synonyms: vec![crate::WordPart {
                part: Some("n.".into()),
                means: vec!["volume".into()],
            }],
            etymology: Some("Old English <bōc>".into()),
            ..Default::default()
        };
        let preview = config.preview(" book ", "a & b\nx < y", true, Some(&entry));
        assert_eq!(
            preview,
            [
                (
                    "Reverse".into(),
                    "book: 书; 预订 Synonyms<br>n. volume".into()
                ),
                ("HTML".into(), "<p>a &amp; b<br>x &lt; y</p>".into()),
                ("Forward".into(), "book Old English &lt;bōc&gt;".into()),
            ]
        );
        let note = config
            .note(" book ", "a & b\nx < y", true, Some(&entry))
            .unwrap();
        for (key, value) in preview {
            assert_eq!(note["fields"][key], value);
        }
    }

    #[test]
    fn incomplete_templates_are_not_submitted() {
        let mut config = Settings::default();
        config.fields[0].1 = "  ".into();
        assert!(config.note("book", "书", false, None).is_err());
        config.fields.clear();
        assert!(config.note("book", "书", false, None).is_err());
    }
}
