//! JSON adapters for the Swift manager. All mutations and archive operations
//! go through the same code as the desktop preferences.
#![forbid(unsafe_code)]
use easydict_mdict::{Dictionary, catalog, companion_paths};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Catalog {
    paths: Vec<PathBuf>,
    disabled: BTreeSet<PathBuf>,
}

fn basename(path: &Path) -> Result<&str, String> {
    path.file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Missing filename".to_owned())
}

// mdictlib exposes the compression tag only in its InvalidData diagnostic.
// Swift's unsupportedCompression carries the same four bytes as a big-endian UInt32.
fn compression_tag(detail: &str) -> Option<u32> {
    let bytes = detail
        .strip_prefix("unknown compression tag: [")?
        .strip_suffix(']')?
        .split(", ")
        .map(|part| u8::from_str_radix(part, 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn import_error(error: catalog::ImportError) -> String {
    use catalog::ImportError::*;
    match error {
        // Foundation's localized NSError includes process-specific paths and
        // object addresses. Preserve the failure category and OS diagnostic.
        Io(error) => format!("NSError: {error}"),
        MissingPasscode | InvalidPasscode(_) => "MDictError: encrypted".into(),
        Decode { .. } => "MDictError: encodingError".into(),
        InvalidData(detail) => {
            if let Some(tag) = compression_tag(&detail) {
                format!("MDictError: unsupportedCompression({tag})")
            } else if detail.starts_with("invalid or oversized zlib block")
                || detail.starts_with("invalid lzo block")
                || detail.contains(" decompressed to ")
            {
                "MDictError: decompressionFailed".into()
            } else {
                format!("MDictError: invalidFormat({detail:?})")
            }
        }
        InvalidFormat(detail) => format!("MDictError: invalidFormat({detail:?})"),
        other => format!("MDictError: invalidFormat({:?})", other.to_string()),
    }
}

impl Catalog {
    fn load(initial: Vec<String>) -> Result<Self, String> {
        let mut records = Self::default();
        for name in initial {
            records.import(name)?;
        }
        Ok(records)
    }

    fn import(&mut self, name: String) -> Result<(), String> {
        let path = std::env::var_os("EASYDICT_MDICT_FIXTURES")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(name);
        let path = catalog::resolve_headword(path, &self.paths).map_err(import_error)?;
        catalog::insert(&mut self.paths, &path);
        Ok(())
    }

    fn snapshot(&self) -> Result<Vec<String>, String> {
        self.paths
            .iter()
            .map(|path| {
                let name = basename(path)?;
                let dictionary = Dictionary::open(path).map_err(|e| e.to_string())?;
                let title = dictionary
                    .title()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| name.rsplit_once('.').map_or(name, |(stem, _)| stem));
                let resources = companion_paths(path);
                let parts = resources
                    .iter()
                    .map(|p| basename(p))
                    .collect::<Result<Vec<_>, _>>()?;
                let enabled = !self.disabled.contains(path);
                Ok(format!("{name}|{enabled}|{title}|{}", parts.join(",")))
            })
            .collect()
    }

    fn set(&mut self, index: i64, enabled: bool) {
        catalog::set_enabled(
            &self.paths,
            &mut self.disabled,
            &self.paths[index as usize],
            enabled,
        );
    }
}

pub fn import_dictionary(initial: Vec<String>, path: String) -> Result<Vec<String>, String> {
    let mut records = Catalog::load(initial)?;
    records.import(path)?;
    records.snapshot()
}

pub fn remove_dictionary(initial: Vec<String>, index: i64) -> Result<Vec<String>, String> {
    let mut records = Catalog::load(initial)?;
    let path = records.paths[index as usize].clone();
    catalog::remove(&mut records.paths, &mut records.disabled, &path);
    records.snapshot()
}

pub fn set_enabled(initial: Vec<String>, index: i64, enabled: bool) -> Result<Vec<String>, String> {
    let mut records = Catalog::load(initial)?;
    records.set(index, enabled);
    records.snapshot()
}

pub fn move_dictionary(
    initial: Vec<String>,
    from: i64,
    offset: i64,
) -> Result<Vec<String>, String> {
    let mut records = Catalog::load(initial)?;
    let to = if offset > from { offset - 1 } else { offset };
    catalog::move_dictionary(&mut records.paths, from as usize, to as usize);
    records.snapshot()
}

pub fn dictionaries_for_lookup(
    initial: Vec<String>,
    disabled: Vec<i64>,
) -> Result<Vec<String>, String> {
    let mut records = Catalog::load(initial)?;
    for index in disabled {
        records.set(index, false);
    }
    catalog::active(&records.paths, &records.disabled)
        .filter(|p| Dictionary::open(p).is_ok())
        .map(|p| basename(p).map(String::from))
        .collect()
}
