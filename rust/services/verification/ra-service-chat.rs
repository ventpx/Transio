mod chat;

pub fn system_message(mode: i64) -> Result<Vec<String>, String> {
    let (role, text) = chat::system_message(mode == 2);
    Ok(vec![role.into(), text.into()])
}

pub fn chat_message_pair(question: String, answer: String) -> Result<Vec<String>, String> {
    Ok(chat::message_pair(&question, &answer)
        .into_iter()
        .flat_map(|(role, text)| [role.to_owned(), text])
        .collect())
}
