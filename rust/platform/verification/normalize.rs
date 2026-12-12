mod normalizer;

pub fn clean(text: String, language: String) -> Result<String, String> {
    Ok(normalizer::normalize(&text, &language))
}
