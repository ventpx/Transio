mod volcano;

pub fn volcano_signing(epoch: i64, body: Vec<String>, host: String) -> Result<Vec<String>, String> {
    let date = chrono::DateTime::from_timestamp(epoch, 0)
        .ok_or("Invalid date")?
        .format("%Y%m%dT%H%M%SZ")
        .to_string();
    // JSONSerialization escapes slashes. Use its on-wire representation as
    // signing input, including for URLs such as a/b in a translation request.
    let json = serde_json::json!({"TextList": body})
        .to_string()
        .replace('/', "\\/");
    let headers = volcano::signing_headers("fixture", "sample", &date, &host, json.as_bytes())?;
    Ok(headers
        .into_iter()
        .flat_map(|(key, value)| [key.to_owned(), value])
        .collect())
}
