mod appearance;
mod audio;
mod navigation;
mod presentation;

pub use audio::{Audio, play};
use easydict_mdict::Dictionary;
pub use navigation::jump;
pub use presentation::{Definition, Media};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

#[derive(PartialEq)]
struct Stamp {
    size: u64,
    modified: Option<SystemTime>,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some(Stamp {
        size: meta.len(),
        modified: meta.modified().ok(),
    })
}

struct Entry {
    files: Vec<(PathBuf, Option<Stamp>)>,
    dictionary: Arc<Dictionary>,
}

impl Entry {
    fn open(path: &Path) -> Result<Self, String> {
        let files = [path.to_owned(), path.with_extension("css")]
            .into_iter()
            .chain(path.parent().map(Path::to_owned))
            .chain(easydict_mdict::companion_paths(path))
            .map(|p| {
                let metadata = stamp(&p);
                (p, metadata)
            })
            .collect();
        let dictionary = Dictionary::open(path).map_err(|e| e.to_string())?;
        Ok(Self {
            files,
            dictionary: Arc::new(dictionary),
        })
    }
}

type Slot = Arc<Mutex<Option<Entry>>>;

/// Keep each dictionary's reader hot while serializing opens only on the
/// same file. Reimport added/replaced MDD or CSS files on the next lookup.
#[derive(Clone, Default)]
pub struct Cache(Arc<Mutex<HashMap<PathBuf, Slot>>>);

impl Cache {
    pub fn lookup(&self, path: &Path, word: &str) -> Result<Option<Definition>, String> {
        let slot = self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .entry(path.to_owned())
            .or_default()
            .clone();
        let mut current = slot.lock().map_err(|e| e.to_string())?;
        let dictionary = match current.as_ref() {
            Some(entry)
                if entry
                    .files
                    .iter()
                    .all(|(p, previous)| *previous == stamp(p)) =>
            {
                Arc::clone(&entry.dictionary)
            }
            _ => Arc::clone(&current.insert(Entry::open(path)?).dictionary),
        };
        drop(current);
        dictionary
            .lookup(word)
            .map_err(|e| e.to_string())?
            .map(|s| Definition::parse(&dictionary, s))
            .transpose()
    }
}

#[test]
fn import_validates_companions_and_rejects_oversized_headers() {
    let headword_path = |path| easydict_mdict::catalog::headword_path(path, &[]);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mdict/verification");
    let dir = tempfile::tempdir().unwrap();
    let mdx = dir.path().join("Sample.MDX");
    let mdd = dir.path().join("sample.001.mdd");
    fs::copy(source.join("sample.001.mdd"), &mdd).unwrap();
    assert_eq!(
        headword_path(mdd.clone()).unwrap_err(),
        "Please import the matching MDX file first"
    );
    assert_eq!(
        headword_path(dir.path().join("sample.txt")).unwrap_err(),
        "Please import an MDX or MDD file"
    );
    fs::copy(source.join("sample.mdx"), &mdx).unwrap();
    assert_eq!(headword_path(mdd.clone()).unwrap(), mdx);
    let exact = mdd.with_extension("mdx");
    fs::copy(&mdx, &exact).unwrap();
    assert_eq!(headword_path(mdd.clone()).unwrap(), exact);
    let existing = [mdx.clone(), exact.clone()];
    assert_eq!(
        easydict_mdict::catalog::headword_path(mdd.clone(), &existing).unwrap(),
        mdx
    );
    fs::remove_file(exact).unwrap();
    fs::write(&mdx, u32::MAX.to_be_bytes()).unwrap();
    assert!(headword_path(mdd).is_err());
    assert!(headword_path(mdx).is_err());
}

/// Load metadata off the UI thread. Do not persist titles or keep whole
/// dictionaries open just because the preferences window was displayed.
pub fn titles(id: iced::window::Id, paths: Vec<PathBuf>) -> iced::Task<crate::Message> {
    iced::Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .filter_map(|path| {
                        let dict = Dictionary::open(&path).ok()?;
                        let title = dict.title()?.trim();
                        (!title.is_empty()).then(|| (path, title.chars().take(128).collect()))
                    })
                    .collect()
            })
            .await
            .unwrap_or_default()
        },
        move |titles| crate::Message::DictionaryTitles(id, titles),
    )
}
