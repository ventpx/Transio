use std::path::Path;
use transio_mdict::Dictionary;

#[test]
fn lookup_keeps_duplicates_and_follows_only_exact_link_targets() {
    fn assert_thread_safe<T: Send + Sync>() {}
    assert_thread_safe::<Dictionary>();

    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.mdx");
    let dictionary = Dictionary::open(file).unwrap();
    assert_eq!(dictionary.title(), Some("Transio Test"));
    for (word, expected) in [
        ("book", Some("<p>书</p>")),
        (" BOOKS ", Some("<p>书</p>\n<p>Volume</p>")),
        ("orphan", Some("@@@LINK=boook")),
        ("cycle", Some("@@@LINK=cycle")),
        ("jogging", Some("to run")),
        ("ctionar", Some("a reference work")),
        ("语言", Some("language")),
        ("", None),
        ("unrelated word", None),
    ] {
        assert_eq!(
            dictionary.lookup(word).unwrap().as_deref(),
            expected,
            "{word}"
        );
    }
}

#[test]
fn encrypted_v2_index_decodes_to_the_original_dictionary() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let path = directory.join("encrypted.mdx");
    transio_mdict::validate_archive(&path).unwrap();
    let encrypted = Dictionary::open(path).unwrap();
    let plain = Dictionary::open(directory.join("sample.mdx")).unwrap();
    assert_eq!(encrypted.title(), Some("Transio Test"));
    assert_eq!(
        encrypted.lookup("book").unwrap().as_deref(),
        Some("<p>书</p>")
    );
    for term in [
        "book",
        " BOOKS ",
        "jogging",
        "loop",
        "orphan",
        "语言",
        "cafe\u{301}",
        "missing",
    ] {
        assert_eq!(encrypted.lookup(term).unwrap(), plain.lookup(term).unwrap());
    }
}
