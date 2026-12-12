//! The resource-resolution part of MDictDictionary.resolveLinks, independent
//! of a browser. A key from an entry can only address the dictionary's MDD.
use crate::{Dictionary, resources::decode_key};
use base64::{Engine, engine::general_purpose::STANDARD};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use regex::Regex;
use std::{fs, path::Path, sync::LazyLock};

const MAX_CSS: usize = 2 * 1024 * 1024;
const MAX_MEDIA: usize = 1536 * 1024;
const MAX_ITEMS: usize = 96;

fn decode(data: &[u8], label: Option<&str>) -> Option<String> {
    let encoding = label
        .and_then(|s| Encoding::for_label(s.as_bytes()))
        .unwrap_or(UTF_8);
    [encoding, UTF_8, UTF_16LE, UTF_16BE]
        .into_iter()
        .find_map(|codec| {
            let value = codec.decode_without_bom_handling_and_without_replacement(data)?;
            Some(value.trim_start_matches('\u{feff}').to_owned())
        })
}

/// Only the same-stem, regular CSS file is read from outside the archive.
/// A dictionary's hrefs cannot cause arbitrary filesystem reads.
pub(crate) fn local_css(mdx: &Path, label: Option<&str>) -> Option<String> {
    let path = mdx.with_extension("css");
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_CSS as u64 {
        return None;
    }
    decode(&fs::read(path).ok()?, label)
}

fn mime(key: &str) -> &'static str {
    let decoded = decode_key(key);
    let path = decoded.split(['?', '#']).next().unwrap_or(&decoded);
    let extension = path.rsplit_once('.').map(|(_, s)| s).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "apng" => "image/apng",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "jpeg" | "jpg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "aac" => "audio/aac",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "oga" | "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

fn local(key: &str) -> bool {
    !key.is_empty() && !key.starts_with(['#', '?']) && !key.starts_with("//") && !key.contains(':')
}

struct Resolver<'a> {
    dict: &'a Dictionary,
    remaining: usize,
    count: usize,
    css_remaining: usize,
}

impl Resolver<'_> {
    fn uri(&mut self, key: &str) -> Option<String> {
        if self.count == 0 || self.remaining == 0 || !local(key) {
            return None;
        }
        let data = self.dict.resource(key).ok()??;
        if data.is_empty() || data.len() > self.remaining {
            return None;
        }
        let mut uri = format!("data:{};base64,", mime(key));
        self.remaining = self
            .remaining
            .checked_sub(uri.len() + data.len().div_ceil(3) * 4)?;
        self.count -= 1;
        STANDARD.encode_string(data, &mut uri);
        Some(uri)
    }

    fn css(&mut self, css: &str) -> String {
        static URL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"(?i)url\(["']?([^"')]+)["']?\)"#).unwrap());
        replace(css, &URL, 1, |key| self.uri(key))
    }
}

// The Swift implementation consumes its per-entry budget from right to
// left. Keep that order without moving the rest of the string per edit.
fn replace(
    source: &str,
    regex: &Regex,
    group: usize,
    mut f: impl FnMut(&str) -> Option<String>,
) -> String {
    let spans: Vec<_> = regex
        .captures_iter(source)
        .filter_map(|m| m.get(group))
        .collect();
    let mut edits = Vec::new();
    for item in spans.into_iter().rev() {
        if let Some(replacement) = f(item.as_str()) {
            edits.push((item.range(), replacement));
        }
    }
    let mut out = String::with_capacity(source.len());
    let mut offset = 0;
    for (span, text) in edits.into_iter().rev() {
        out.push_str(&source[offset..span.start]);
        out.push_str(&text);
        offset = span.end;
    }
    out.push_str(&source[offset..]);
    out
}

pub(crate) fn resolve(
    dict: &Dictionary,
    html: &str,
    stylesheet: Option<&str>,
    encoding: Option<&str>,
) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<link\b[^>]*>").unwrap());
    static REL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\brel\s*=\s*["']?stylesheet["']?"#).unwrap());
    static HREF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\bhref\s*=\s*["']([^"']+)["']"#).unwrap());
    static SRC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)(?:src|poster)\s*=\s*["']([^"']+)["']"#).unwrap());
    static SRCSET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)srcset\s*=\s*["']([^"']+)["']"#).unwrap());
    static AUDIO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)new\s+Audio\((.*?)\)").unwrap());
    static SOUND: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:^|[^A-Za-z0-9_-])((?:mdict-sound|sound)://[^"'\s)<>]+)"#).unwrap()
    });

    let mut r = Resolver {
        dict,
        remaining: MAX_MEDIA,
        count: MAX_ITEMS,
        css_remaining: MAX_CSS,
    };
    let mut out = html.replace("entry://", "mdict-entry://");
    if html.contains('<') || html.contains("://") {
        out = replace(&out, &LINK, 0, |tag| {
            if !REL.is_match(tag) || r.css_remaining == 0 {
                return None;
            }
            let key = HREF.captures(tag)?.get(1)?.as_str();
            if !local(key) {
                return None;
            }
            let bytes = dict.resource(key).ok()??;
            if bytes.is_empty() {
                return None;
            }
            r.css_remaining = r.css_remaining.checked_sub(bytes.len())?;
            Some(format!(
                "<style>{}</style>",
                r.css(&decode(&bytes, encoding)?)
            ))
        });
        out = replace(&out, &SRC, 1, |key| r.uri(key));
        out = replace(&out, &SRCSET, 1, |items| {
            Some(
                items
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(|item| {
                        let mut words = item.split_ascii_whitespace();
                        let Some(uri) = words.next().and_then(|key| r.uri(key)) else {
                            return item.to_owned();
                        };
                        let mut value = uri.replace(',', "%2C");
                        for descriptor in words {
                            value.push(' ');
                            value.push_str(descriptor);
                        }
                        value
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        });
        out = r.css(&out);
        out = replace(&out, &AUDIO, 0, |snippet| {
            let arg = AUDIO
                .captures(snippet)?
                .get(1)?
                .as_str()
                .replace("&quot;", "");
            let data = r.uri(arg.trim_matches(['"', '\'', ' ']))?;
            Some(format!("new Audio('{data}')"))
        });
        out = replace(&out, &SOUND, 1, |link| r.uri(link.split_once("://")?.1));
    }
    if let Some(css) = stylesheet {
        let mut prefix = String::from("<style>");
        prefix.push_str(&r.css(css));
        prefix.push_str("</style>");
        out.insert_str(0, &prefix);
    }
    out
}
