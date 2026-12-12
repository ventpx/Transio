//! Key names used in the Swift Defaults suite. The identifier is delimited on both sides.
pub fn service(service: &str, key: &str, identifier: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let first = key.graphemes(true).next().unwrap_or("");
    let suffix = if identifier.is_empty() {
        String::new()
    } else {
        format!("_{identifier}_")
    };
    format!(
        "EZ{service}{}{}{suffix}Key",
        first.to_uppercase(),
        &key[first.len()..]
    )
}

pub fn window(input: bool, index: i64) -> String {
    let name = if input {
        "InputFieldCellVisible"
    } else {
        "SelectLanguageCellVisible"
    };
    format!("EZConfiguration_{name}_Window{index}_Key")
}
