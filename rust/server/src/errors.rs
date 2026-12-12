use super::ApiError;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/messages.rs"));

fn messages() -> &'static [&'static str; 6] {
    static ROW: OnceLock<usize> = OnceLock::new();
    let index = ROW.get_or_init(|| {
        sys_locale::get_locales()
            .find_map(|locale| {
                let locale = locale.to_ascii_lowercase().replace('_', "-");
                let language = locale.split('-').next()?;
                let name = match language {
                    "zh" if locale
                        .split('-')
                        .any(|v| matches!(v, "hant" | "tw" | "hk" | "mo")) =>
                    {
                        "zh-Hant"
                    }
                    "zh" => "zh-Hans",
                    other => other,
                };
                MESSAGES.iter().position(|(lang, _)| *lang == name)
            })
            .unwrap_or(0)
    });
    &MESSAGES[*index].1
}

fn query_error(kind: usize, detail: &str) -> ApiError {
    let labels = messages();
    let mut message = format!("\u{200b}{}, {}", labels[0], labels[kind]);
    if !detail.is_empty() {
        message.push_str(": ");
        message.push_str(detail);
    }
    ApiError::bad(message)
}

pub(super) fn unsupported_service(service: &str) -> ApiError {
    query_error(2, service)
}

pub(super) fn api(detail: &str) -> ApiError {
    query_error(1, detail)
}

pub(super) fn parameter(detail: &str) -> ApiError {
    query_error(3, detail)
}

pub(super) fn unrepresentable_number(value: &str) -> ApiError {
    corrupted(
        &format!("Number {value} is not representable in Swift."),
        None,
    )
}

pub(super) fn wrong_type(field: &str, expected: &str, actual: &str) -> String {
    format!(
        "Value was not of type '{expected}' at path '{field}'. Expected to decode {expected} but found {actual} instead."
    )
}

pub(super) fn no_dictionary_result(loaded: bool) -> ApiError {
    query_error(4, if loaded { "" } else { messages()[5] })
}

pub(super) fn missing_field(field: &str) -> ApiError {
    ApiError::bad(format!(
        "No such key '{field}' at path ''. No value associated with key CodingKeys(stringValue: \"{field}\", intValue: nil) (\"{field}\")."
    ))
}

pub(super) fn null(field: &str, kind: &str) -> ApiError {
    let what = if field.is_empty() {
        "keyed decoding container".to_owned()
    } else {
        format!("value of type {kind}")
    };
    ApiError::bad(format!(
        "No value found (expected type '{kind}') at path '{field}'. Cannot get {what} -- found null value instead."
    ))
}

pub(super) fn form_type(field: &str, kind: &str) -> ApiError {
    ApiError::bad(format!(
        "Value was not of type '{kind}' at path '{field}'. Data found at '{field}' was not {kind}."
    ))
}

pub(super) fn malformed_json(input: &[u8], error: serde_json::Error) -> ApiError {
    let line = error.line();
    let column = error.column();
    let index = input
        .split_inclusive(|b| *b == b'\n')
        .take(line.saturating_sub(1))
        .map(<[u8]>::len)
        .sum::<usize>()
        + column.saturating_sub(1);
    if error.is_eof() || index >= input.len() {
        return corrupted("Unexpected end of file", None);
    }
    let description = error.to_string();
    let context = if description.starts_with("trailing characters") {
        " after top-level value"
    } else if description.starts_with("expected ident") {
        let start = input[..index]
            .iter()
            .rposition(|b| !b.is_ascii_alphabetic())
            .map_or(0, |n| n + 1);
        match input.get(start) {
            Some(b'n') => " in expected null value",
            Some(b't' | b'f') => " in expected boolean value",
            _ => "",
        }
    } else {
        ""
    };
    let byte = char::from(input[index]);
    // Foundation consumes an invalid first key byte, but its display column
    // never advances past the last byte of the input.
    let key_error = description.starts_with("key must be a string");
    let index = index + usize::from(key_error);
    let column = column + usize::from(key_error && index < input.len());
    corrupted(
        &format!("Unexpected character '{byte}'{context} around line {line}, column {column}."),
        Some(index),
    )
}

fn corrupted(reason: &str, index: Option<usize>) -> ApiError {
    let position = index
        .map(|i| format!(", NSJSONSerializationErrorIndex={i}"))
        .unwrap_or_default();
    ApiError::bad(format!(
        "Data corrupted at path ''. The given data was not valid JSON. Underlying error: Error Domain=NSCocoaErrorDomain Code=3840 \"{reason}\" UserInfo={{NSDebugDescription={reason}{position}}}."
    ))
}
