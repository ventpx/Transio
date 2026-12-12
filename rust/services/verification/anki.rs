//! Adapter for the same 10 fields as AnkiEasydictField in the original app.
mod anki_template;

pub fn render(template: String, word: String, back: String, html: String) -> Result<String, String> {
    Ok(anki_template::render(
        &template,
        &[
            ("Word", &word),
            ("FullResult", &back),
            ("DictionaryHTML", &html),
            ("DictionaryText", ""),
            ("Definition", ""),
            ("Translation", ""),
            ("Exchange", ""),
            ("Related", ""),
            ("Etymology", ""),
            ("Phonetic", ""),
        ],
    ))
}
