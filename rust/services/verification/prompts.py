"""Record original Swift query prompts and compare all roles and examples in order.

The adapter supplies the language preference, query mode and word classifier
flags. It does not exercise desktop language detection, tokenization or HTTP.
"""
from pathlib import Path
import argparse
import json
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SERVICE = HERE.parents[2] / "Easydict/Swift/Service"


def reference():
    base = (SERVICE / "OpenAI/StreamService+Prompt.swift").read_text()
    message = (SERVICE / "OpenAI/ChatMessage.swift").read_text()
    ocr = (SERVICE / "OpenAI/StreamService.swift").read_text()
    hint = ocr.index("        let languageHint = from == .auto")
    original_prompt = ocr[hint:ocr.index("        let text = try await recognizeImage", hint)]
    source = [
        "import Foundation",
        """enum Language: String {
            case auto = "auto"
            case english = "English"
            case simplifiedChinese = "Simplified-Chinese"
            case traditionalChinese = "Traditional-Chinese"
            case classicalChinese = "Classical-Chinese"
        }
        enum EZQueryTextType {
            case dictionary, sentence, translation
        }
        struct EZLanguageManager {
            static func shared() -> Self { Self() }
            func isChineseLanguage(_ language: Language) -> Bool {
                language == .simplifiedChinese || language == .traditionalChinese
            }
        }
        struct StreamService {
            let answer: Language
            let isWordFlag: Bool
            let isPhraseFlag: Bool
        }
        """,
        message[message.index("func systemMessage("):],
        base[base.index("extension StreamService"):base.index("extension StreamService {\n    /// Built-in")],
        base[base.index("extension Language"):],
        """public func visionPrompt(_ language: Int) -> String {
            let from: Language
            switch language {
            case 1: from = .english
            case 2: from = .simplifiedChinese
            case 3: from = .traditionalChinese
            case 4: from = .classicalChinese
            default: from = .auto
            }
        """ + original_prompt + """
            return prompt
        }""",
    ]
    for tool in ("Polishing", "Summary", "Explain"):
        code = (SERVICE / "AITool" / (tool + "Service.swift")).read_text()
        section = code[code.index("override func chatMessageDicts"):code.index("// swiftlint:enable")]
        source.append("struct " + tool + " {\n    let answer: Language\n" + section.replace("override func", "func"))
    source.append(r"""
    public func messages(_ text: String, _ mode: Int, _ chinese: Bool, _ word: Bool, _ phrase: Bool, _ sourceChinese: Bool, _ answerChinese: Bool) -> [String] {
        let target: Language = chinese ? .simplifiedChinese : .english
        let reply: Language = answerChinese ? .simplifiedChinese : .english
        let param = ChatQueryParam(text: text, sourceLanguage: sourceChinese ? .simplifiedChinese : .english, targetLanguage: target,
                                   queryType: .translation, enableSystemPrompt: true)
        let stream = StreamService(answer:reply, isWordFlag:word, isPhraseFlag:phrase)
        let list: [ChatMessage]
        switch mode {
            case 2: list = stream.dictMessages(param)
            case 4: list = stream.sentenceMessages(param)
            case 5: list = Polishing(answer:reply).chatMessageDicts(param)
            case 6: list = Summary(answer:reply).chatMessageDicts(param)
            case 7: list = Explain(answer:reply).chatMessageDicts(param)
            default: list = stream.translationMessages(param)
        }
        return list.map { "\($0.role.rawValue): \($0.content)" }
    }""")
    return ("\n".join(source)
            .replace("MyConfiguration.shared.firstLanguage", "answer")
            .replace("word.isEnglishWord", "isWordFlag")
            .replace("word.isEnglishPhrase", "isPhraseFlag")
            .replace("word.isChineseWord", "isWordFlag"))


def verify(work):
    work.mkdir(parents=True, exist_ok=True)
    source = work / "reference"
    source.mkdir()
    (source / "Messages.swift").write_text(reference())
    bridge = source / "rust/chat-prompts"

    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", source, "Messages.swift", "--name", "chat-prompts", "--end-state", "scaffold")
    inputs = work / "queries.jsonl"
    rows = [
        {"fn": "messages", "args": [text, mode, chinese, word, phrase, source_chinese, answer_chinese]}
        for text, word, phrase in [
            ("running", True, False), ("let go", False, True),
            ('hello "world"!\n{translation}', False, False), ("🫶🏻á中", False, False)
        ]
        for mode in [1, 2, 4, 5, 6, 7]
        for chinese in [True, False]
        for source_chinese in [True, False]
        for answer_chinese in [True, False]
    ]
    rows.extend({"fn": "visionPrompt", "args": [i]} for i in range(5))
    inputs.write_text("".join(json.dumps(row)+"\n" for row in rows))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "prompts.rs", bridge / "src/port.rs")
    dest = bridge / "src/port"
    dest.mkdir(exist_ok=True)
    shutil.copy(HERE.parent / "src/prompts.rs", dest)
    (dest / "prompts").mkdir(exist_ok=True)
    for module in ("examples.rs", "chat.rs"):
        shutil.copy(HERE.parent / "src/prompts" / module, dest / "prompts")
    subprocess.run(["cargo", "fmt", "--manifest-path", bridge / "Cargo.toml"], check=True)
    run("build", bridge)
    run("diff", bridge)
    run("gate", bridge)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path)
    args = parser.parse_args()
    if args.work_dir:
        verify(args.work_dir.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="easydict-prompts-") as work:
            verify(Path(work))
