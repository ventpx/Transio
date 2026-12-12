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

/// The source app accepts either the headword file or a numbered companion archive.
pub fn headword_path(path: PathBuf) -> Result<PathBuf, String> {
    easydict_mdict::validate_archive(&path).map_err(|e| e.to_string())?;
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
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut best: Option<(usize, PathBuf)> = None;
    for item in dir.read_dir().map_err(|e| e.to_string())?.flatten() {
        let candidate = item.path();
        if candidate
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mdx"))
            && let Some(stem) = candidate.file_stem().and_then(|s| s.to_str())
            && let Some(rank) = bases
                .iter()
                .position(|name| stem.eq_ignore_ascii_case(name))
            && best.as_ref().is_none_or(|(previous, _)| rank < *previous)
        {
            best = Some((rank, candidate));
            if rank == 0 {
                break;
            }
        }
    }
    let (_, mdx) = best.ok_or("Please import the matching MDX file first")?;
    easydict_mdict::validate_archive(&mdx).map_err(|e| e.to_string())?;
    Ok(mdx)
}

#[test]
fn import_validates_companions_and_rejects_oversized_headers() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mdict/verification");
    let dir = tempfile::tempdir().unwrap();
    let mdx = dir.path().join("Sample.MDX");
    let mdd = dir.path().join("sample.001.mdd");
    fs::copy(source.join("sample.001.mdd"), &mdd).unwrap();
    assert!(headword_path(mdd.clone()).is_err());
    fs::copy(source.join("sample.mdx"), &mdx).unwrap();
    assert_eq!(headword_path(mdd.clone()).unwrap(), mdx);
    fs::write(&mdx, u32::MAX.to_be_bytes()).unwrap();
    assert!(headword_path(mdd).is_err());
    assert!(headword_path(mdx).is_err());
}
