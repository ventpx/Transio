use easydict_platform::recognize_image;
use std::path::Path;

// Calls the real installed OCR engine. Linux needs tesseract + eng; Windows needs English OCR.
#[test]
#[ignore = "requires installed OS OCR with English support"]
fn recognizes_local_english_image() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/english.png");
    let actual = recognize_image(&path, "en-US").unwrap();
    assert_eq!(actual.trim(), "Easy dictionary");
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
