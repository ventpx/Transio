use std::{collections::HashSet, path::Path};

// A decoder failure leaves text recognition available, including file formats only the OS handles.
pub(super) fn payloads(path: &Path) -> Vec<String> {
    let Ok(reader) = image::ImageReader::open(path) else {
        return Vec::new();
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return Vec::new();
    };
    let Ok(image) = reader.decode() else {
        return Vec::new();
    };
    let gray = image.into_luma8();
    let mut qr = quircs::Quirc::default();
    qr.identify(gray.width() as usize, gray.height() as usize, gray.as_raw())
        .filter_map(|code| String::from_utf8(code.ok()?.decode().ok()?.payload).ok())
        .collect()
}

pub(super) fn merge(mut recognized: String, codes: Vec<String>) -> String {
    let normalize = |s: &str| s.replace("\r\n", "\n").trim().to_owned();
    let mut seen: HashSet<String> = recognized.split("\n\n").map(normalize).collect();
    for code in codes {
        let key = normalize(&code);
        if !key.is_empty() && seen.insert(key) {
            if !recognized.is_empty() {
                recognized.push_str("\n\n");
            }
            recognized.push_str(&code);
        }
    }
    recognized
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appends_raw_payload_only_once_after_document_text() {
        let codes = vec![
            "  body\r\nline ".into(),
            "one\r\ntwo".into(),
            "one\ntwo".into(),
            " ".into(),
        ];
        assert_eq!(
            merge("body\nline".into(), codes),
            "body\nline\n\none\r\ntwo"
        );
    }
}
