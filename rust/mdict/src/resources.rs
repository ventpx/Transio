use mdictlib::{MddFile, Result};
use percent_encoding::percent_decode_str;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub(crate) struct Resources {
    mdx_path: PathBuf,
    readers: OnceLock<Vec<MddFile>>,
}

impl Resources {
    pub fn new(mdx_path: &Path) -> Self {
        Self {
            mdx_path: mdx_path.to_owned(),
            readers: OnceLock::new(),
        }
    }

    pub fn read(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let readers = self.readers.get_or_init(|| {
            companion_paths(&self.mdx_path)
                .into_iter()
                .filter_map(|p| MddFile::open(p).ok())
                .collect()
        });
        let decoded = decode_key(key);
        let raw = decoded.split(['?', '#']).next().unwrap_or_default();
        let normalized = raw.replace('/', "\\");
        let without_slash = normalized.strip_prefix('\\').unwrap_or(&normalized);
        let with_slash = format!("\\{without_slash}");
        let candidates = [raw, normalized.as_str(), &with_slash, without_slash];
        for reader in readers {
            for (i, candidate) in candidates.iter().enumerate() {
                if !candidates[..i].contains(candidate)
                    && let Some(resource) = reader.lookup(candidate)?
                {
                    return Ok(Some(resource.into_parts().1));
                }
            }
        }
        Ok(None)
    }
}

pub(crate) fn decode_key(key: &str) -> Cow<'_, str> {
    let bytes = key.as_bytes();
    for (i, byte) in bytes.iter().enumerate() {
        if *byte == b'%'
            && !bytes
                .get(i + 1..i + 3)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        {
            return Cow::Borrowed(key);
        }
    }
    percent_decode_str(key)
        .decode_utf8()
        .unwrap_or(Cow::Borrowed(key))
}

pub fn companion_paths(mdx: &Path) -> Vec<PathBuf> {
    let Some(base) = mdx.file_stem().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let folder = mdx
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let base = base.to_lowercase();
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                return false;
            };
            let name = name.to_lowercase();
            extension.eq_ignore_ascii_case("mdd")
                && path.is_file()
                && (name == base
                    || name
                        .strip_prefix(&base)
                        .and_then(|tail| tail.strip_prefix('.'))
                        .is_some_and(|digits| {
                            (1..=3).contains(&digits.len())
                                && digits.bytes().all(|b| b.is_ascii_digit())
                        }))
        })
        .collect();
    paths.sort();
    paths
}
