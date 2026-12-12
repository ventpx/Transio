//! Template substitutions follow AnkiTemplateRenderer. Only explicitly marked HTML is raw.
use regex::{Captures, Regex};
use std::sync::LazyLock;

pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([^{}]+)\}").unwrap());
    TOKEN
        .replace_all(template, |caps: &Captures<'_>| {
            let Some(&(name, value)) = values
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&caps[1]))
            else {
                return caps[0].to_owned();
            };
            if name == "DictionaryHTML" {
                return value.to_owned();
            }
            escape(value)
        })
        .trim()
        .to_owned()
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], "<br>")
}
