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
    stylesheet: Option<String>,
    headwords: OnceLock<Box<[Headword]>>,
}

struct Headword {
    key: Box<str>,
    // Most dictionary keys are already normalized.
    original: Option<Box<str>>,
}

impl Dictionary {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if !path.as_ref().metadata()?.is_file() {
            return Err(mdictlib::Error::InvalidFormat(
                "Not a regular dictionary file",
            ));
        }
        let mdx = MdxFile::open(path.as_ref())?;
        Ok(Self {
            stylesheet: crate::html::local_css(path.as_ref(), mdx.header().encoding_label()),
            mdx,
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

    /// A missing MDX format means HTML in the source reader.
    pub fn is_html(&self) -> bool {
        self.mdx
            .header()
            .format()
            .is_none_or(|f| f.to_ascii_lowercase().contains("html"))
    }

    /// Returns text or self-contained HTML with local media resolved. This is still
    /// untrusted dictionary content and must never be executed by a script engine.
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
            records = self.fallback(word)?;
        }
        if records.is_empty() {
            return Ok(None);
        }
        let mut visited = HashSet::from([self.normalized(word)]);
        let text = self.resolve(records, &mut visited, 0)?.join("\n");
        Ok(Some(if self.is_html() {
            crate::html::resolve(
                self,
                &text,
                self.stylesheet.as_deref(),
                self.mdx.header().encoding_label(),
            )
        } else {
            text
        }))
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

    fn indexed_headwords(&self) -> Result<&[Headword]> {
        if let Some(words) = self.headwords.get() {
            return Ok(words);
        }
        let mut words = Vec::new();
        let mut seen = HashSet::new();
        for entry in self.mdx.keys() {
            let original = entry?.into_key();
            let key = self.normalized(original.trim()).into_boxed_str();
            if seen.insert(key.clone()) {
                let original = (original != key.as_ref()).then(|| original.into_boxed_str());
                words.push(Headword { key, original });
            }
        }
        drop(seen);
        Ok(self.headwords.get_or_init(|| words.into_boxed_slice()))
    }

    // Match the first usable result among the original eight candidates.
    // A successful prefix lookup never needs a fuzzy scan of the full index.
    fn fallback(&self, query: &str) -> Result<Vec<String>> {
        let query = self.normalized(query);
        let words = self.indexed_headwords()?;
        let mut seen = Vec::with_capacity(8);
        let mut distance = Fuzzy::new(&query);
        for pass in 0..3 {
            for entry in words {
                let key = entry.key.as_ref();
                let matches = match pass {
                    0 => key.starts_with(&query),
                    1 => key.contains(&query),
                    _ => distance.matches(key),
                };
                let word = entry.original.as_deref().unwrap_or(key);
                if !matches || seen.contains(&word) {
                    continue;
                }
                let records = self.exact(word)?;
                if !records.is_empty() {
                    return Ok(records);
                }
                seen.push(word);
                if seen.len() == 8 {
                    return Ok(Vec::new());
                }
            }
        }
        Ok(Vec::new())
    }
}

// Swift measures edit distance in Characters. Split the query once, reuse
// the same storage for all candidates, and skip segmentation for plain ASCII.
struct Fuzzy<'a> {
    query: &'a str,
    clusters: Vec<&'a str>,
    candidate: Vec<&'a str>,
    previous: Vec<usize>,
    current: Vec<usize>,
}

impl<'a> Fuzzy<'a> {
    fn new(query: &'a str) -> Self {
        let clusters = query.graphemes(true).collect::<Vec<_>>();
        Self {
            query,
            candidate: Vec::new(),
            previous: vec![0; clusters.len() + 1],
            current: vec![0; clusters.len() + 1],
            clusters,
        }
    }

    fn matches(&mut self, word: &'a str) -> bool {
        if self.query.is_ascii()
            && word.is_ascii()
            && !self.query.contains('\r')
            && !word.contains('\r')
        {
            return within_two_edits(
                self.query.as_bytes(),
                word.as_bytes(),
                &mut self.previous,
                &mut self.current,
            );
        }
        self.candidate.clear();
        self.candidate
            .extend(word.graphemes(true).take(self.clusters.len() + 3));
        within_two_edits(
            &self.clusters,
            &self.candidate,
            &mut self.previous,
            &mut self.current,
        )
    }
}

fn within_two_edits<'a, T: PartialEq>(
    query: &[T],
    word: &[T],
    mut previous: &'a mut [usize],
    mut current: &'a mut [usize],
) -> bool {
    if query.len().abs_diff(word.len()) > 2 {
        return false;
    }
    // A path with at most two edits cannot reach cells outside this band.
    // Set both edges explicitly so recycled rows cannot affect the result.
    for (j, value) in previous.iter_mut().take(4).enumerate() {
        *value = j;
    }
    for (i, letter) in word.iter().enumerate() {
        let start = i.saturating_sub(2);
        let end = query.len().min(i + 3);
        current[start] = if start == 0 { i + 1 } else { 3 };
        let mut lowest = current[start];
        for j in start..end {
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + usize::from(letter != &query[j]));
            lowest = lowest.min(current[j + 1]);
        }
        if lowest > 2 {
            return false;
        }
        if end < query.len() {
            current[end + 1] = 3;
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[query.len()] <= 2
}

#[test]
fn banded_fuzzy_matching_reuses_rows_without_leaking_previous_scores() {
    // Compare the optimized edit-distance band on every length and
    // relative position in a small mixed-ASCII/grapheme alphabet.
    fn distance(a: &str, b: &str) -> usize {
        let mut scores: Vec<_> = (0..=b.graphemes(true).count()).collect();
        for (i, x) in a.graphemes(true).enumerate() {
            let mut next = vec![i + 1];
            for (j, y) in b.graphemes(true).enumerate() {
                next.push(
                    (scores[j] + usize::from(x != y))
                        .min(scores[j + 1] + 1)
                        .min(next[j] + 1),
                );
            }
            scores = next;
        }
        scores[scores.len() - 1]
    }

    let mut terms = vec![String::new()];
    for term in 1..64 {
        let prefix = &terms[(term - 1) / 2];
        terms.push(format!("{prefix}{}", if term % 2 == 0 { "a" } else { "b" }));
    }
    terms.extend(["👩‍💻", "a👩‍💻b", "ab👩‍💻ab", "🇯🇵abc", "🇯🇵🇯🇵", "e\u{301}\r\n"].map(str::to_owned));
    for a in &terms {
        let mut matcher = Fuzzy::new(a);
        for b in &terms {
            assert_eq!(matcher.matches(b), distance(a, b) <= 2, "{a:?} <-> {b:?}");
        }
    }
}
