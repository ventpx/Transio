//! Replay the Swift oracle's portable cases on every desktop target.
use easydict_mdict::{Dictionary, inflected_forms, ripemd128};
use serde_json::{Value, json};
use std::path::Path;

#[test]
fn matches_swift_recording() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("verification/sample.mdx");
    let dictionary = Dictionary::open(file).unwrap();
    for (index, line) in include_str!("../verification/baseline.jsonl")
        .lines()
        .enumerate()
    {
        let row: Value = serde_json::from_str(line).unwrap();
        let arg = &row["args"][0];
        let actual = match row["fn"].as_str().unwrap() {
            "digestBytes" => json!(ripemd128(
                &serde_json::from_value::<Vec<u8>>(arg.clone()).unwrap()
            )),
            "inflectedForms" => json!(inflected_forms(arg.as_str().unwrap())),
            "lookupResourceSample" => json!(dictionary.resource(arg.as_str().unwrap()).unwrap()),
            "lookupSample" => match dictionary.lookup(arg.as_str().unwrap()).unwrap() {
                Some(text) => json!(["entry", text]),
                None => json!(["missing"]),
            },
            function => panic!("unexpected recorded function {function}"),
        };
        assert_eq!(actual, row["ok"], "Swift recording line {}", index + 1);
    }
}
