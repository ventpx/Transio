#![forbid(unsafe_code)]

#[path = "digest.rs"]
mod digest;

pub fn ripemd128(values: Vec<i64>) -> Result<Option<Vec<i64>>, String> {
    let bytes: Result<Vec<u8>, _> = values.into_iter().map(u8::try_from).collect();
    Ok(bytes.ok().map(|input| {
        digest::ripemd128(&input)
            .into_iter()
            .map(i64::from)
            .collect()
    }))
}
