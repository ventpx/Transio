//! Dictionary Services lookups adapted from Easydict's TTTDictionary and AppleDictionary.
//! Only copy owned strings out of a lookup. Dictionary and record handles stay on the
//! calling thread. CoreServices exports the record APIs in its SDK but omits their headers.
use core_foundation::{
    array::{CFArray, CFArrayRef},
    base::{CFRange, CFType, CFTypeRef, TCFType},
    set::{CFSet, CFSetGetCount, CFSetGetValues},
    string::{
        CFString, CFStringCreateMutableCopy, CFStringCreateWithSubstring, CFStringFold,
        CFStringRef, CFStringTransform, kCFCompareCaseInsensitive, kCFCompareDiacriticInsensitive,
    },
};
use objc2::rc::autoreleasepool;
use std::ptr::{null, null_mut};
use unicode_segmentation::UnicodeSegmentation;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn DCSCopyAvailableDictionaries() -> CFTypeRef;
    fn DCSGetActiveDictionaries() -> CFArrayRef;
    fn DCSDictionaryGetName(dictionary: CFTypeRef) -> CFStringRef;
    fn DCSGetTermRangeInString(dictionary: CFTypeRef, text: CFStringRef, offset: isize) -> CFRange;
    fn DCSCopyRecordsForSearchString(
        dictionary: CFTypeRef,
        text: CFStringRef,
        method: u64,
        limit: i64,
    ) -> CFArrayRef;
    fn DCSRecordGetHeadword(record: CFTypeRef) -> CFStringRef;
    fn DCSRecordCopyData(record: CFTypeRef, version: isize) -> CFStringRef;
    fn DCSCopyTextDefinition(
        dictionary: CFTypeRef,
        text: CFStringRef,
        range: CFRange,
    ) -> CFStringRef;
}

/// One matching headword, with the source dictionary's name, plain text and original App CSS markup.
#[derive(Debug)]
pub struct AppleDictionaryEntry {
    pub dictionary: String,
    pub text: String,
    pub html: String,
}

// Dictionary Services initializes a process-wide catalog lazily. Serialize
// queries with enumeration so the preferences and lookup workers cannot
// initialize or access that catalog concurrently.
static CATALOG: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn dictionaries(active: bool) -> Result<Vec<(String, CFType)>, String> {
    // SAFETY: The Get result is retained and the Copy result consumed. Check the container
    // type before reading it. Each dictionary is retained separately before the owner drops.
    unsafe {
        let owner = if active {
            let raw = DCSGetActiveDictionaries();
            if raw.is_null() {
                return Err("Could not read the enabled Apple dictionaries.".into());
            }
            CFType::wrap_under_get_rule(raw.cast())
        } else {
            let raw = DCSCopyAvailableDictionaries();
            if raw.is_null() {
                return Err("Could not read the installed Apple dictionaries.".into());
            }
            CFType::wrap_under_create_rule(raw)
        };
        let raw = owner.as_CFTypeRef();
        let handles: Vec<CFTypeRef> = if owner.type_of() == CFSet::<CFTypeRef>::type_id() {
            let mut values = vec![null(); CFSetGetCount(raw.cast()) as usize];
            CFSetGetValues(raw.cast(), values.as_mut_ptr());
            values
        } else if owner.type_of() == CFArray::<CFTypeRef>::type_id() {
            let array = CFArray::<CFTypeRef>::wrap_under_get_rule(raw.cast());
            array.iter().map(|item| *item).collect()
        } else {
            return Err("Unexpected Dictionary Services collection type.".into());
        };
        Ok(handles
            .into_iter()
            .filter_map(|item| {
                let name = DCSDictionaryGetName(item);
                if name.is_null() {
                    return None;
                }
                Some((
                    CFString::wrap_under_get_rule(name).to_string(),
                    CFType::wrap_under_get_rule(item),
                ))
            })
            .collect())
    }
}

/// All installed names, including dictionaries which are currently disabled in Dictionary.app.
pub fn apple_dictionary_names() -> Result<Vec<String>, String> {
    let _guard = CATALOG.lock().unwrap_or_else(|e| e.into_inner());
    autoreleasepool(|_| {
        let mut names: Vec<_> = dictionaries(false)?
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    })
}

fn fold(text: &str, chinese: bool) -> String {
    let input = CFString::new(text);
    // SAFETY: Fold and transform an owned mutable copy, consuming it only after all writes.
    unsafe {
        let value = CFStringCreateMutableCopy(null(), 0, input.as_concrete_TypeRef());
        if value.is_null() {
            return text.to_owned();
        }
        CFStringFold(
            value,
            kCFCompareCaseInsensitive | kCFCompareDiacriticInsensitive,
            null(),
        );
        if chinese {
            let transform = CFString::from_static_string("Hant-Hans");
            CFStringTransform(value, null_mut(), transform.as_concrete_TypeRef(), 0);
        }
        CFString::wrap_under_create_rule(value.cast()).to_string()
    }
}

fn matches_headword(word: &str, headword: &str) -> bool {
    let chinese = word.chars().any(|c| matches!(c, '㐀'..='鿿'));
    let query = fold(word, chinese);
    let head = fold(headword, chinese);
    if head.replace(&query, "") == "-" {
        return false;
    }
    if chinese {
        return word.graphemes(true).count() == 1
            || head
                .replace(|c: char| c.is_ascii_alphabetic(), "")
                .contains(&query);
    }
    // The service may return just the first token of a phrase or a camelCase identifier.
    if word.split_whitespace().count() > 1 {
        return head.contains(&query);
    }
    if word.chars().all(|c| c.is_ascii_alphabetic())
        && word.len() <= 30
        && word.chars().skip(1).any(|c| c.is_ascii_uppercase())
        && word.chars().any(|c| c.is_ascii_lowercase())
        && query != head
        && query.contains(&head)
    {
        return false;
    }
    true
}

fn lookup(word: &str, name: &str, dict: &CFType, entries: &mut Vec<AppleDictionaryEntry>) {
    let query = CFString::new(word);
    let dictionary = dict.as_CFTypeRef();
    // SAFETY: The origin is a retained Dictionary Services handle. The queried string,
    // substring and arrays outlive all access to their contents. Ranges use UTF-16 units.
    unsafe {
        let range = DCSGetTermRangeInString(dictionary, query.as_concrete_TypeRef(), 0);
        if range.location < 0
            || range.length <= 0
            || range.location.saturating_add(range.length) > query.char_len()
        {
            return;
        }
        let substring = CFStringCreateWithSubstring(null(), query.as_concrete_TypeRef(), range);
        if substring.is_null() {
            return;
        }
        let term = CFString::wrap_under_create_rule(substring);
        let records = DCSCopyRecordsForSearchString(dictionary, term.as_concrete_TypeRef(), 0, 0);
        if records.is_null() {
            return;
        }
        let records = CFArray::<CFTypeRef>::wrap_under_create_rule(records);
        for record in records.iter() {
            let head = DCSRecordGetHeadword(*record);
            if head.is_null()
                || !matches_headword(word, &CFString::wrap_under_get_rule(head).to_string())
            {
                continue;
            }
            let read = |version| {
                let value = DCSRecordCopyData(*record, version);
                (!value.is_null()).then(|| CFString::wrap_under_create_rule(value).to_string())
            };
            // TTTDictionaryVersionHTMLWithAppCSS and TTTDictionaryVersionText.
            if let Some(html) = read(1).filter(|s| !s.is_empty()) {
                entries.push(AppleDictionaryEntry {
                    dictionary: name.to_owned(),
                    html,
                    text: read(3).unwrap_or_default(),
                });
            }
        }
    }
}

/// With no filter, follow Dictionary.app's active order. With a filter, search exactly the
/// supplied names in request order. Unknown names never fall through to unrelated dictionaries.
pub fn apple_dictionary_entries(
    word: &str,
    names: Option<&[String]>,
) -> Result<Vec<AppleDictionaryEntry>, String> {
    let word = word.trim();
    if word.is_empty() || names.is_some_and(<[String]>::is_empty) {
        return Ok(Vec::new());
    }
    let _guard = CATALOG.lock().unwrap_or_else(|e| e.into_inner());
    autoreleasepool(|_| {
        let mut entries = Vec::new();
        let dicts = dictionaries(names.is_none())?;
        if let Some(names) = names {
            for name in names {
                if let Some((_, dictionary)) = dicts.iter().find(|(n, _)| n == name) {
                    lookup(word, name, dictionary, &mut entries);
                }
            }
        } else {
            for (name, dictionary) in &dicts {
                lookup(word, name, dictionary, &mut entries);
            }
        }
        Ok(entries)
    })
}

/// Query active dictionaries and label each source. The public plain-text API remains
/// usable when this system cannot enumerate Dictionary Services records.
pub fn system_definition(word: &str) -> Result<Option<String>, String> {
    if let Ok(entries) = apple_dictionary_entries(word, None) {
        let texts: Vec<_> = entries
            .iter()
            .filter(|e| !e.text.trim().is_empty())
            .map(|e| format!("{}\n{}", e.dictionary, e.text))
            .collect();
        if !texts.is_empty() {
            return Ok(Some(texts.join("\n\n")));
        }
        if entries.is_empty() {
            return Ok(None);
        }
    }
    let _guard = CATALOG.lock().unwrap_or_else(|e| e.into_inner());
    let value = CFString::new(word.trim());
    if value.char_len() == 0 {
        return Ok(None);
    }
    // SAFETY: Null selects the system dictionary set. The live CFString covers this UTF-16
    // range and this call owns any non-null Copy result.
    unsafe {
        let raw = DCSCopyTextDefinition(
            null(),
            value.as_concrete_TypeRef(),
            CFRange::init(0, value.char_len()),
        );
        Ok((!raw.is_null()).then(|| CFString::wrap_under_create_rule(raw).to_string()))
    }
}
