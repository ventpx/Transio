// ChatMessage.swift
const TRANSLATION_SYSTEM: &str = "You are a translation expert proficient in various languages, focusing solely on translating text without interpretation. You accurately understand the meanings of proper nouns, idioms, metaphors, allusions, and other obscure words in sentences, translating them appropriately based on the context and language environment. The translation should be natural and fluent. Only return the translated text, without including redundant quotes or additional notes.";
const DICTIONARY_SYSTEM: &str = "You are a word search assistant skilled in multiple languages and knowledgeable in etymology. You can help search for words, phrases, slang, abbreviations, and other information. Prioritize queries from authoritative dictionary databases, such as the Oxford Dictionary, Cambridge Dictionary, and Wikipedia. If a word or abbreviation has multiple meanings, look up the most commonly used ones.";

pub(super) fn system_message(dictionary: bool) -> (&'static str, &'static str) {
    (
        "system",
        if dictionary {
            DICTIONARY_SYSTEM
        } else {
            TRANSLATION_SYSTEM
        },
    )
}

pub(super) fn message_pair(question: &str, answer: &str) -> [(&'static str, String); 2] {
    [
        ("user", question.to_owned()),
        ("assistant", answer.to_owned()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_messages_without_formatting_content() {
        let input = "☕\n\t";
        let reply = " assistant: ";
        let result = message_pair(input, reply);
        assert_eq!(
            result,
            [("user", input.to_owned()), ("assistant", reply.to_owned())]
        );
        assert_ne!(system_message(true), system_message(false));
    }
}
