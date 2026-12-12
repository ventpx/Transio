use easydict_platform::recognize_image;
use std::path::Path;

// Calls the real installed OCR engine. Linux needs tesseract + eng; Windows needs English OCR.
#[test]
#[ignore = "requires installed OS OCR with English support"]
fn recognizes_local_english_image() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/english.png");
    let actual = recognize_image(&path, "en-US").unwrap();
    assert_eq!(actual.trim(), "Easy dictionary");
    let page = easydict_platform::preview_image(&path, "en-US").unwrap();
    assert_eq!(page.text, actual);
    assert!(!page.reflowed);
    assert!(
        page.bands
            .iter()
            .flatten()
            .flatten()
            .any(|line| !line.text.trim().is_empty())
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires an enabled English system dictionary"]
fn reads_a_definition_from_the_system_dictionary() {
    let definition = easydict_platform::system_definition("dictionary")
        .unwrap()
        .unwrap();
    assert!(!definition.trim().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires a named Apple dictionary with an English entry"]
fn selected_dictionary_returns_its_original_html_and_never_falls_back() {
    use easydict_platform::{apple_dictionary_entries, apple_dictionary_names};
    let active = apple_dictionary_entries("dictionary", None).unwrap();
    let selected = &active
        .first()
        .expect("enable an English dictionary")
        .dictionary;
    assert!(apple_dictionary_names().unwrap().contains(selected));
    let entries =
        apple_dictionary_entries("dictionary", Some(std::slice::from_ref(selected))).unwrap();
    assert!(!entries.is_empty());
    assert!(
        entries
            .iter()
            .all(|e| e.dictionary == *selected && !e.text.is_empty() && e.html.contains('<'))
    );
    assert!(
        apple_dictionary_entries("dictionary", Some(&["Missing dictionary fixture".into()]))
            .unwrap()
            .is_empty()
    );
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires the macOS Natural Language framework"]
fn recognizes_local_sentence_languages() {
    use easydict_platform::apple_language;
    assert_eq!(
        apple_language("Bonjour tout le monde, comment allez-vous aujourd'hui ?"),
        Some("fr")
    );
    assert_eq!(
        apple_language("This is an example of an English sentence."),
        Some("en")
    );
    assert_eq!(apple_language("1234."), None);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires macOS Vision with Simplified Chinese recognition"]
fn reads_vertical_poetry_in_right_to_left_column_order() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), include_bytes!("fixtures/vertical.png")).unwrap();
    assert_eq!(
        recognize_image(file.path(), "zh-CN").unwrap(),
        "床前明月光\n疑是地上霜"
    );
}
