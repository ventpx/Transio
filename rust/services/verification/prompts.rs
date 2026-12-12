mod prompts;
use prompts::QueryMode;

pub fn messages(
    text: String,
    mode: i64,
    chinese: bool,
    word: bool,
    phrase: bool,
    source_chinese: bool,
    answer_chinese: bool,
) -> Result<Vec<String>, String> {
    let mode = match mode {
        2 => QueryMode::Dictionary,
        4 => QueryMode::Sentence,
        5 => QueryMode::Polishing,
        6 => QueryMode::Summary,
        7 => QueryMode::Explain,
        _ => QueryMode::Translation,
    };
    let to = if chinese {
        "Simplified-Chinese"
    } else {
        "English"
    };
    let from = if source_chinese {
        "Simplified-Chinese"
    } else {
        "English"
    };
    let answer = if answer_chinese {
        "Simplified-Chinese"
    } else {
        "English"
    };
    Ok(
        prompts::messages(mode, &text, from, to, answer, word, phrase)
            .into_iter()
            .map(|(role, content)| format!("{role}: {content}"))
            .collect(),
    )
}

pub fn vision_prompt(language: i64) -> Result<String, String> {
    Ok(prompts::vision_prompt(match language {
        1 => "English",
        2 => "Simplified-Chinese",
        3 => "Traditional-Chinese",
        4 => "Classical-Chinese",
        _ => "auto",
    }))
}
