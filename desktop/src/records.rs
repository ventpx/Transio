use crate::Query;
use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub text: String,
    pub source: String,
    pub target: String,
    pub translation: Option<String>,
    pub timestamp: String,
}

impl Record {
    pub(super) fn from_query(query: &Query, translation: Option<String>) -> Self {
        Self {
            text: query.text.clone(),
            source: query.source.clone(),
            target: query.target.clone(),
            translation,
            timestamp: Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Records {
    pub history: Vec<Record>,
    pub favorites: Vec<Record>,
}

impl Records {
    pub fn load() -> Result<Self, String> {
        Self::read(&crate::settings::config_path("records.json")?)
    }

    fn read(path: &Path) -> Result<Self, String> {
        match File::open(path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file)).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn update(&mut self, apply: impl FnOnce(&mut Self)) -> Result<(), String> {
        self.update_at(&crate::settings::config_path("records.json")?, apply)
    }

    fn update_at(&mut self, path: &Path, apply: impl FnOnce(&mut Self)) -> Result<(), String> {
        let dir = path.parent().ok_or("No configuration directory.")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("records.lock"))
            .map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|e| e.to_string())?;
        let mut current = Self::read(path)?;
        apply(&mut current);
        crate::settings::save_json(path, &current, false)?;
        *self = current;
        Ok(())
    }

    pub fn remember(&mut self, record: Record) {
        self.history.retain(|r| r.text != record.text);
        self.history.insert(0, record);
        self.history.truncate(1_000);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VocabularyEntry<'a> {
    text: &'a str,
    source_language: &'a str,
    target_language: &'a str,
    translated_text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    dictionary_entry: Option<&'a transio_services::DictionaryEntry>,
    timestamp: String,
}

// Reads the last byte because an existing notebook from another tool may have no trailing LF.
pub(super) fn append_vocabulary(
    dir: &Path,
    query: &Query,
    translation: &str,
    dictionary_entry: Option<&transio_services::DictionaryEntry>,
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(dir.join("words.jsonl"))
        .map_err(|e| e.to_string())?;
    file.try_lock().map_err(|e| e.to_string())?;
    let end = file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let mut line = Vec::new();
    if end > 0 {
        file.seek(SeekFrom::End(-1)).map_err(|e| e.to_string())?;
        let mut last = [0u8; 1];
        file.read_exact(&mut last).map_err(|e| e.to_string())?;
        if last[0] != b'\n' {
            line.push(b'\n');
        }
    }
    serde_json::to_writer(
        &mut line,
        &VocabularyEntry {
            text: &query.text,
            source_language: &query.source,
            target_language: &query.target,
            translated_text: translation,
            dictionary_entry,
            timestamp: Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
        },
    )
    .map_err(|e| e.to_string())?;
    line.push(b'\n');
    file.write_all(&line)
        .and_then(|()| file.sync_data())
        .map_err(|e| e.to_string())
}

const HEADER: [&str; 5] = [
    "queryText",
    "queryFromLanguage",
    "queryToLanguage",
    "translatedResult",
    "timestamp",
];

fn language_name(code: &str, chinese: bool) -> &str {
    transio_services::LANGUAGES
        .iter()
        .find(|(tag, _)| *tag == code)
        .map_or(code, |(_, english)| {
            crate::languages::label(code, english, chinese).0
        })
}

fn language_code(value: &str) -> String {
    transio_services::LANGUAGES
        .iter()
        .find(|(code, en)| {
            value == *code || value == *en || value == crate::languages::label(code, en, true).0
        })
        .map_or(value, |(code, _)| *code)
        .into()
}

pub fn export(path: &Path, records: &[Record], chinese: bool) -> Result<(), String> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing folder")?)
        .map_err(|e| e.to_string())?;
    {
        let mut csv = csv::Writer::from_writer(&mut file);
        csv.write_record(HEADER).map_err(|e| e.to_string())?;
        for record in records {
            let time = chrono::DateTime::parse_from_rfc3339(&record.timestamp)
                .map(|t| t.to_utc().to_rfc3339_opts(SecondsFormat::Secs, true))
                .unwrap_or_else(|_| record.timestamp.clone());
            csv.write_record([
                &record.text,
                language_name(&record.source, chinese),
                language_name(&record.target, chinese),
                record.translation.as_deref().unwrap_or_default(),
                &time,
            ])
            .map_err(|e| e.to_string())?;
        }
        csv.flush().map_err(|e| e.to_string())?;
    }
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

pub fn import(path: &Path) -> Result<Vec<Record>, String> {
    let mut reader = csv::Reader::from_path(path).map_err(|e| e.to_string())?;
    if !reader
        .headers()
        .map_err(|e| e.to_string())?
        .iter()
        .eq(HEADER)
    {
        return Err("Expected a Transio Favorites or History CSV file.".into());
    }
    reader
        .records()
        .map(|row| {
            let row = row.map_err(|e| e.to_string())?;
            chrono::DateTime::parse_from_rfc3339(&row[4]).map_err(|e| e.to_string())?;
            Ok(Record {
                text: row[0].to_owned(),
                source: language_code(&row[1]),
                target: language_code(&row[2]),
                translation: (!row[3].is_empty()).then(|| row[3].to_owned()),
                timestamp: row[4].to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buffered_updates_keep_interleaved_edits_and_leave_invalid_files_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("records.json");
        let mut first = Records::default();
        let mut second = Records::default();
        let record = Record {
            text: "sample".repeat(4096),
            translation: Some("中文\n".repeat(4096)),
            source: "en".into(),
            target: "zh-CN".into(),
            timestamp: "2026-12-12T08:00:00+08:00".into(),
        };
        first
            .update_at(&path, |r| r.remember(record.clone()))
            .unwrap();
        second
            .update_at(&path, |r| r.favorites.push(record.clone()))
            .unwrap();
        first.update_at(&path, |r| r.history.clear()).unwrap();
        let saved = Records::read(&path).unwrap();
        assert!(saved.history.is_empty());
        assert_eq!(saved.favorites[0].translation, record.translation);
        fs::write(&path, b"{").unwrap();
        assert!(first.update_at(&path, |r| r.favorites.clear()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        assert_eq!(first.favorites.len(), 1);
    }

    #[test]
    fn localized_csv_roundtrips_multiline_definitions() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("words.csv");
        let record = Record {
            text: "book, n.".into(),
            translation: Some("书\n“书籍”".into()),
            source: "en".into(),
            target: "zh-CN".into(),
            timestamp: "2026-12-12T08:00:00+08:00".into(),
        };
        export(&path, std::slice::from_ref(&record), true).unwrap();
        let saved = import(&path).unwrap();
        assert_eq!(saved[0].timestamp, "2026-12-12T00:00:00Z");
        assert_eq!(saved[0].source, "en");
        assert_eq!(saved[0].target, "zh-CN");
        assert_eq!(saved[0].translation, record.translation);
    }
}
