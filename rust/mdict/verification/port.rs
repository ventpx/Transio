//! Wire adapters for Rust Anything's Swift recording.
#![forbid(unsafe_code)]

pub fn digest_bytes(values: Vec<i64>) -> Result<Option<Vec<i64>>, String> {
    let bytes: Result<Vec<_>, _> = values.into_iter().map(u8::try_from).collect();
    Ok(bytes.ok().map(|input| {
        easydict_mdict::ripemd128(&input)
            .into_iter()
            .map(i64::from)
            .collect()
    }))
}

pub fn inflected_forms(word: String) -> Result<Vec<String>, String> {
    Ok(easydict_mdict::inflected_forms(&word))
}

pub fn lookup_sample(word: String, path: String) -> Result<Vec<String>, String> {
    if !path.ends_with(".mdx") {
        return Ok(vec!["unsupported file".to_owned()]);
    }
    Ok(
        match easydict_mdict::Dictionary::open(fixture_path(&path))
            .and_then(|dict| dict.lookup(&word))
        {
            Ok(Some(text)) => vec!["entry".to_owned(), text],
            Ok(None) => vec!["missing".to_owned()],
            Err(_) => vec!["unreadable".to_owned()],
        },
    )
}

pub fn lookup_resource_sample(key: String, path: String) -> Result<Option<Vec<i64>>, String> {
    if !path.ends_with(".mdx") {
        return Ok(None);
    }
    Ok(easydict_mdict::Dictionary::open(fixture_path(&path))
        .and_then(|dict| dict.resource(&key))
        .ok()
        .flatten()
        .map(|bytes| bytes.into_iter().map(i64::from).collect()))
}

fn fixture_path(path: &str) -> std::path::PathBuf {
    std::env::var_os("EASYDICT_MDICT_FIXTURES").map_or_else(
        || path.into(),
        |root| std::path::PathBuf::from(root).join(path),
    )
}
