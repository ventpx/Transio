use super::ApiError;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/messages.rs"));

fn messages() -> &'static [&'static str; 3] {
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
    ApiError::bad(format!("\u{200b}{}, {}: {detail}", labels[0], labels[kind]))
}

pub(super) fn unsupported_service(service: &str) -> ApiError {
    query_error(2, service)
}

pub(super) fn api(detail: &str) -> ApiError {
    query_error(1, detail)
}

/// Match the Vapor decoder for a missing top-level request field.
pub(super) fn decoding(detail: String) -> String {
    let Some((_, suffix)) = detail.split_once("missing field `") else {
        return detail;
    };
    let Some((field, _)) = suffix.split_once('`') else {
        return detail;
    };
    format!(
        "No such key '{field}' at path ''. No value associated with key CodingKeys(stringValue: \"{field}\", intValue: nil) (\"{field}\")."
    )
}
