//! Lookup result and the original local HTTP API's serializable dictionary fields.
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct Translation {
    pub text: String,
    pub dictionary_entry: Option<DictionaryEntry>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryEntry {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub phonetics: Vec<Phonetic>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<WordPart>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exchanges: Vec<Exchange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Phonetic {
    pub word: String,
    pub language: &'static str,
    pub value: String,
    #[serde(rename = "speakURL")]
    pub speak_url: String,
    pub accent: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct WordPart {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub means: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Exchange {
    pub name: String,
    pub words: Vec<String>,
}
