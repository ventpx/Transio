use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use mdictlib::{MatchMode, MdxFile, Result};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::inflected_forms;

const MAX_SEARCH_ENTRIES: u64 = 200_000;
const MAX_LINK_DEPTH: usize = 8;

/// A file-backed MDX reader. The fallback search index is built on the first miss.
pub struct Dictionary {
    mdx: MdxFile,
    resources: crate::resources::Resources,
    headwords: OnceLock<Vec<(String, String)>>,
}

impl Dictionary {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            mdx: MdxFile::open(path.as_ref())?,
            resources: crate::resources::Resources::new(path.as_ref()),
            headwords: OnceLock::new(),
        })
    }

    /// Reads the resource from an adjacent same-name or numbered companion MDD.
    /// Searches only imported dictionary archives, never arbitrary filesystem paths.
    pub fn resource(&self, key: &str) -> Result<Option<Vec<u8>>> {
        self.resources.read(key)
    }

    pub fn title(&self) -> Option<&str> {
        self.mdx.header().title()
    }

    /// Returns the dictionary's original text or HTML, resolving headword links.
    pub fn lookup(&self, word: &str) -> Result<Option<String>> {
        let word = word.trim();
        if word.is_empty() {
            return Ok(None);
        }
        let mut records = self.exact(word)?;
        if records.is_empty() {
            for candidate in inflected_forms(word) {
                records = self.exact(&candidate)?;
                if !records.is_empty() {
                    break;
                }
            }
        }
        if records.is_empty() && self.mdx.len() <= MAX_SEARCH_ENTRIES {
            for candidate in self.candidates(word)? {
                records = self.exact(candidate)?;
                if !records.is_empty() {
                    break;
                }
            }
        }
        if records.is_empty() {
            return Ok(None);
        }
        let mut visited = HashSet::from([self.normalized(word)]);
        Ok(Some(self.resolve(records, &mut visited, 0)?.join("\n")))
    }

    fn resolve(
        &self,
        records: Vec<String>,
        visited: &mut HashSet<String>,
        depth: usize,
    ) -> Result<Vec<String>> {
        let mut definitions = Vec::new();
        for text in records {
            let Some(link) = text
                .trim()
                .strip_prefix("@@@LINK=")
                .map(str::trim)
                .filter(|w| !w.is_empty())
            else {
                definitions.push(text);
                continue;
            };
            let key = self.normalized(link);
            if depth >= MAX_LINK_DEPTH || !visited.insert(key.clone()) {
                definitions.push(text);
                continue;
            }
            let linked = self.exact(link)?;
            if linked.is_empty() {
                definitions.push(text);
            } else {
                definitions.extend(self.resolve(linked, visited, depth + 1)?);
            }
            visited.remove(&key);
        }
        Ok(definitions)
    }

    fn exact(&self, word: &str) -> Result<Vec<String>> {
        let Some(matches) = self
            .mdx
            .locate_with_mode(word, MatchMode::IncludeCaseVariants)?
        else {
            return Ok(Vec::new());
        };
        // Swift collects physical records in key-block order, even for case variants.
        let mut ordinals: Vec<_> = matches.iter().collect();
        ordinals.sort_unstable();
        let query = self.normalized(word);
        let mut records = Vec::new();
        for ordinal in ordinals {
            if let Some(entry) = self.mdx.entry_at(ordinal)?
                && self.normalized(entry.key()) == query
            {
                let text = entry.text().replace('\0', "");
                if !text.is_empty() {
                    records.push(text);
                }
            }
        }
        Ok(records)
    }

    fn normalized(&self, word: &str) -> String {
        if self.mdx.header().key_case_sensitive() {
            word.nfc().collect()
        } else {
            word.chars().flat_map(char::to_lowercase).nfc().collect()
        }
    }

    fn indexed_headwords(&self) -> Result<&[(String, String)]> {
        if let Some(words) = self.headwords.get() {
            return Ok(words);
        }
        let mut words = Vec::new();
        let mut seen = HashSet::new();
        for entry in self.mdx.keys() {
            let original = entry?.into_key();
            let normalized = self.normalized(original.trim());
            if seen.insert(normalized.clone()) {
                words.push((original, normalized));
            }
        }
        Ok(self.headwords.get_or_init(|| words))
    }

    fn candidates(&self, query: &str) -> Result<Vec<&str>> {
        let query = self.normalized(query);
        let words = self.indexed_headwords()?;
        let mut results = Vec::new();
        for pass in 0..3 {
            for (word, key) in words {
                let matches = match pass {
                    0 => key.starts_with(&query),
                    1 => key.contains(&query),
                    _ => within_two_edits(&query, key),
                };
                if matches && !results.contains(&word.as_str()) {
                    results.push(word.as_str());
                    if results.len() == 8 {
                        return Ok(results);
                    }
                }
            }
        }
        Ok(results)
    }
}

// Swift compares Characters (extended grapheme clusters) in its edit-distance fallback.
fn within_two_edits(query: &str, word: &str) -> bool {
    let left = query.graphemes(true);
    let right: Vec<_> = word.graphemes(true).collect();
    if left.clone().count().abs_diff(right.len()) > 2 {
        return false;
    }
    let mut previous: Vec<_> = (0..=right.len()).collect();
    let mut current = vec![0; previous.len()];
    for (i, a) in left.enumerate() {
        current[0] = i + 1;
        let mut lowest = current[0];
        for (j, b) in right.iter().enumerate() {
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + usize::from(a != *b));
            lowest = lowest.min(current[j + 1]);
        }
        if lowest > 2 {
            return false;
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()] <= 2
}
