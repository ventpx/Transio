//! Operations on the ordered MDX list stored in desktop preferences.
//! Disabled entries keep their positions. Removing a reference never deletes a file.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

static PART_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\d{1,3}$").expect("valid dictionary part number pattern"));

pub(crate) fn base_name(stem: &str) -> Option<&str> {
    PART_NUMBER.find(stem).map(|m| &stem[..m.start()])
}

pub(crate) fn name_key(stem: &str) -> String {
    stem.to_lowercase().nfc().collect()
}

pub use mdictlib::Error as ImportError;

/// User-facing diagnostics for the desktop file picker.
pub fn headword_path(path: PathBuf, imported: &[PathBuf]) -> Result<PathBuf, String> {
    resolve_headword(path, imported).map_err(|error| match error {
        ImportError::InvalidFormat(detail) => detail.to_owned(),
        other => other.to_string(),
    })
}

/// Resolve an MDX or MDD selection while preserving the underlying reader error.
pub fn resolve_headword(path: PathBuf, imported: &[PathBuf]) -> Result<PathBuf, ImportError> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if extension.eq_ignore_ascii_case("mdx") {
        crate::validate_archive(&path)?;
        return Ok(path);
    }
    if !extension.eq_ignore_ascii_case("mdd") {
        return Err(ImportError::InvalidFormat(
            "Please import an MDX or MDD file",
        ));
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or(ImportError::InvalidFormat("Missing MDict file name."))?;
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let files = folder
        .read_dir()?
        .filter_map(Result::ok)
        .map(|item| item.path());
    let mdx = match_companion(stem, imported, files).ok_or(ImportError::InvalidFormat(
        "Please import the matching MDX file first",
    ))?;
    crate::validate_archive(&mdx)?;
    crate::validate_archive(&path)?;
    Ok(mdx)
}

/// Resolve each candidate separately. A case-folded alias must never shadow
/// the original spelling on a case-sensitive volume. Between the numbered and
/// unnumbered candidates, Swift uses the order of existing imports first.
fn match_companion(
    stem: &str,
    imported: &[PathBuf],
    files: impl Iterator<Item = PathBuf>,
) -> Option<PathBuf> {
    let names = [Some(stem), base_name(stem)];
    let folded = names.map(|s| s.map(name_key));
    let mut choices = [None, None];
    for candidate in files {
        let Some(ext) = candidate.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("mdx") {
            continue;
        }
        let Some(name) = candidate.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let key = name_key(name);
        let Some(rank) = folded.iter().position(|n| n.as_ref() == Some(&key)) else {
            continue;
        };
        let exact = ext == "mdx" && names[rank].is_some_and(|s| s.nfc().eq(name.nfc()));
        let index = imported
            .iter()
            .position(|p| *p == candidate)
            .unwrap_or(usize::MAX);
        let choice = (!exact, index, candidate);
        if choices[rank].as_ref().is_none_or(|old| &choice < old) {
            choices[rank] = Some(choice);
        }
    }
    choices
        .into_iter()
        .flatten()
        .min_by_key(|(_, index, _)| *index)
        .map(|(_, _, path)| path)
}

/// A repeated import refreshes resources without changing order or enablement.
pub fn insert(paths: &mut Vec<PathBuf>, path: &Path) -> bool {
    if paths.iter().any(|p| p == path) {
        return false;
    }
    paths.push(path.to_owned());
    true
}

pub fn remove(paths: &mut Vec<PathBuf>, disabled: &mut BTreeSet<PathBuf>, path: &Path) {
    paths.retain(|p| p != path);
    disabled.remove(path);
}

pub fn set_enabled(
    paths: &[PathBuf],
    disabled: &mut BTreeSet<PathBuf>,
    path: &Path,
    enabled: bool,
) {
    if !paths.iter().any(|p| p == path) {
        return;
    }
    if enabled {
        disabled.remove(path);
    } else {
        disabled.insert(path.to_owned());
    }
}

/// The desktop arrows pass a destination index after removal, unlike SwiftUI's
/// insertion offset in the original list.
pub fn move_dictionary(paths: &mut [PathBuf], from: usize, to: usize) {
    if from >= paths.len() || to >= paths.len() {
        return;
    }
    if from < to {
        paths[from..=to].rotate_left(1);
    } else if from > to {
        paths[to..=from].rotate_right(1);
    }
}

/// Readers are loaded lazily in the desktop's dictionary cache.
pub fn active<'a>(
    paths: &'a [PathBuf],
    disabled: &'a BTreeSet<PathBuf>,
) -> impl Iterator<Item = &'a PathBuf> {
    paths.iter().filter(|path| !disabled.contains(*path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reimport_does_not_reenable_or_reorder_a_dictionary() {
        let mut paths: Vec<_> = ["a.mdx", "b.mdx", "c.mdx"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        let mut disabled = BTreeSet::new();
        let a = Path::new("a.mdx");
        set_enabled(&paths, &mut disabled, a, false);
        assert!(!insert(&mut paths, a));
        move_dictionary(&mut paths, 0, 2);
        assert_eq!(paths[2], a);
        assert_eq!(active(&paths, &disabled).count(), 2);
        remove(&mut paths, &mut disabled, a);
        assert!(disabled.is_empty());
        assert!(insert(&mut paths, a));
        assert_eq!(active(&paths, &disabled).count(), 3);
    }

    #[test]
    fn prefer_exact_case_within_each_candidate_then_import_order() {
        let files = ["Book.mdx", "book.mdx", "book.001.mdx"].map(PathBuf::from);
        for order in [
            files.clone(),
            [files[2].clone(), files[1].clone(), files[0].clone()],
        ] {
            assert_eq!(
                match_companion("book", &files[..1], order.into_iter()),
                Some(files[1].clone())
            );
        }
        assert_eq!(
            match_companion("book.001", &[], files.iter().cloned()),
            Some(files[2].clone())
        );
        assert_eq!(
            match_companion("book.001", &files, files.iter().cloned()),
            Some(files[1].clone())
        );
        let mixed = ["Sample.MDX", "sample.001.mdx"].map(PathBuf::from);
        assert_eq!(
            match_companion("sample.001", &mixed, mixed.iter().cloned()),
            Some(mixed[0].clone())
        );
    }

    #[test]
    fn part_numbers_and_equivalent_unicode_filenames() {
        assert_eq!(base_name("词典.٠٢"), Some("词典"));
        assert_eq!(base_name("abc.1234"), None);
        assert_eq!(name_key("CAFÉ"), name_key("cafe\u{301}"));
    }
}
