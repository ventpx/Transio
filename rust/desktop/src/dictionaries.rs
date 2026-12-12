use easydict_mdict::Dictionary;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

struct Entry {
    size: u64,
    modified: Option<SystemTime>,
    dictionary: Arc<Dictionary>,
}

/// Reuses the MDX headword index across searches and reopens files replaced on disk.
#[derive(Clone, Default)]
pub struct Cache(Arc<Mutex<HashMap<PathBuf, Entry>>>);

impl Cache {
    pub fn lookup(&self, path: &Path, word: &str) -> Result<Option<Definition>, String> {
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        let (size, modified) = (meta.len(), meta.modified().ok());
        let mut files = self.0.lock().map_err(|e| e.to_string())?;
        let dictionary = match files.get(path) {
            Some(entry) if entry.size == size && entry.modified == modified => {
                Arc::clone(&entry.dictionary)
            }
            _ => {
                let dict = Arc::new(Dictionary::open(path).map_err(|e| e.to_string())?);
                files.insert(
                    path.into(),
                    Entry {
                        size,
                        modified,
                        dictionary: dict.clone(),
                    },
                );
                dict
            }
        };
        drop(files);
        dictionary
            .lookup(word)
            .map_err(|e| e.to_string())?
            .map(|s| Definition::parse(&dictionary, s))
            .transpose()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Media {
    pub illustrations: Vec<iced::widget::image::Handle>,
    pub links: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub text: String,
    pub media: Media,
}

impl Definition {
    fn parse(dictionary: &Dictionary, html: String) -> Result<Self, String> {
        let mut media = Media::default();
        if !html.contains('<') {
            return Ok(Self { text: html, media });
        }
        let renderer = html2text::config::plain();
        let dom = renderer
            .parse_html(html.as_bytes())
            .map_err(|e| e.to_string())?;
        let mut stack = vec![dom.document.clone()];
        let mut pixels_left = 8_000_000;
        while let Some(node) = stack.pop() {
            stack.extend(node.children.borrow().iter().rev().cloned());
            let html2text::Element { name, attrs, .. } = &node.data else {
                continue;
            };
            for attr in attrs.borrow().iter() {
                let value = attr.value.as_ref();
                match (name.local.as_ref(), attr.name.local.as_ref()) {
                    ("img", "src") if media.illustrations.len() < 16 && pixels_left > 0 => {
                        if let Some(image) = illustration(dictionary, value, &mut pixels_left) {
                            media.illustrations.push(image);
                        }
                    }
                    ("a", "href") if media.links.len() < 32 => {
                        if let Some(term) = value.strip_prefix("entry://")
                            && !term.is_empty()
                            && !media.links.iter().any(|s| s == term)
                        {
                            media.links.push(term.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
        let tree = renderer
            .dom_to_render_tree(&dom)
            .map_err(|e| e.to_string())?;
        let text = renderer
            .render_to_string(tree, 100)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            text: text.trim_end().to_owned(),
            media,
        })
    }
}

// Resolve images inside the local MDD only. Keep decoded pixels bounded across the whole card.
fn illustration(
    dict: &Dictionary,
    key: &str,
    budget: &mut u64,
) -> Option<iced::widget::image::Handle> {
    let bytes = dict.resource(key).ok()??;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let (width, height) = (image.width(), image.height());
    *budget = budget.checked_sub(u64::from(width) * u64::from(height))?;
    Some(iced::widget::image::Handle::from_rgba(
        width,
        height,
        image.to_rgba8().into_raw(),
    ))
}

/// The source app accepts either the headword file or a numbered companion archive.
pub fn headword_path(path: PathBuf) -> Result<PathBuf, String> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mdx"))
    {
        return Ok(path);
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Missing MDict file name.")?;
    let mut bases = vec![stem];
    if let Some((base, number)) = stem.rsplit_once('.')
        && (1..=3).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        bases.push(base);
    }
    let dir = path.parent().ok_or("Missing MDict directory.")?;
    let files = dir
        .read_dir()
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect::<Vec<_>>();
    for base in bases {
        if let Some(file) = files.iter().find(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mdx"))
                && p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(base))
        }) {
            return Ok(file.clone());
        }
    }
    Err("Place the companion MDD beside its matching MDX file.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_local_mdd_images_and_keeps_internal_links() {
        let dict = Dictionary::open(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../mdict/verification/sample.mdx"),
        )
        .unwrap();
        let html = r#"<p>book</p><img src="img/pixel%20icon.gif"><img src="https://example.invalid/photo.jpg"><a href="entry://word">other</a>"#;
        let entry = Definition::parse(&dict, html.into()).unwrap();
        assert_eq!(entry.media.illustrations.len(), 1);
        assert_eq!(entry.media.links, ["word"]);
        assert!(entry.text.contains("book"));
    }
}
