// Use the application's translations for HTTP QueryError messages.
use serde_json::Value;
use std::{env, fmt::Write as _, fs, path::PathBuf};

fn main() {
    let catalog = "../../Easydict/App/Localizable.xcstrings";
    println!("cargo:rerun-if-changed={catalog}");
    let values: Value = serde_json::from_slice(&fs::read(catalog).expect("localization catalog"))
        .expect("valid catalog JSON");
    let mut table = String::from("pub(crate) const MESSAGES: &[(&str, [&str; 3])] = &[\n");
    for locale in ["en", "es", "ja", "sk", "ur", "zh-Hans", "zh-Hant"] {
        let row = [
            "query_failed",
            "api_error",
            "unsupported_service_type_error",
        ]
        .map(|key| {
            values["strings"][key]["localizations"][locale]["stringUnit"]["value"]
                .as_str()
                .expect("translated query error")
        });
        writeln!(table, "({locale:?}, {row:?}),").unwrap();
    }
    table.push_str("];\n");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo output directory"));
    fs::write(out_dir.join("messages.rs"), table).expect("write HTTP localization");
}
