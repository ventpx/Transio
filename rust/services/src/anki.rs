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

impl Settings {
    pub fn note(
        &self,
        word: &str,
        result: &str,
        dictionary: bool,
        entry: Option<&DictionaryEntry>,
    ) -> Result<Value, String> {
        let phonetic = entry
            .map(|e| {
                e.phonetics
                    .iter()
                    .map(|p| format!("{} /{}/", p.accent, p.value))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let exchange = entry
            .map(|e| {
                e.exchanges
                    .iter()
                    .map(|e| format!("{} {}", e.name, e.words.join(", ")))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let definition = entry
            .map(|e| {
                e.parts
                    .iter()
                    .map(|p| {
                        format!("{} {}", p.part.as_deref().unwrap_or(""), p.means.join("；"))
                            .trim()
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let text = if dictionary { result } else { "" };
        let html = escape(text);
        let values = [
            ("Word", word),
            ("FullResult", result),
            ("Phonetic", &phonetic),
            ("Definition", &definition),
            ("Translation", result),
            ("DictionaryText", text),
            ("DictionaryHTML", &html),
            ("Exchange", &exchange),
            ("Related", ""),
            ("Etymology", ""),
        ];
        let mut fields = serde_json::Map::new();
        for (key, template) in &self.fields {
            let key = key.trim();
            let value = render(template, &values);
            if key.is_empty()
                || fields
                    .insert(key.to_owned(), Value::String(value))
                    .is_some()
            {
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

pub async fn add_note(endpoint: &str, note: Value) -> Result<(), String> {
    let url = crate::endpoint_url(endpoint).map_err(|e| e.to_string())?;
    let response = crate::client()
        .map_err(|e| e.to_string())?
        .post(url)
        .timeout(Duration::from_secs(10))
        .json(&json!({"action":"addNote","version":6,"params":{"note":note}}))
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
    if !body["result"].is_u64() {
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
}
