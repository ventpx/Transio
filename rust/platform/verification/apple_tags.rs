#[path = "tags.rs"]
mod tags;

pub fn shortcut(tag: String) -> Result<Option<String>, String> {
    Ok(tags::shortcut(&tag).map(str::to_owned))
}

pub fn vision(tag: String, preferences: Vec<String>, modern: bool) -> Result<String, String> {
    Ok(tags::vision(&tag, &preferences, modern).join("|"))
}
