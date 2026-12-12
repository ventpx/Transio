#!/usr/bin/env python3
"""Run Rust Anything against Easydict's original Anki template substitution and escaping."""
from pathlib import Path
import json
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ORIGINAL = HERE.parents[2] / "Easydict/Swift/Feature/AnkiConnect/AnkiConnectClient.swift"


def reference():
    original = ORIGINAL.read_text()

    def extract(start, end):
        offset = original.index(start)
        return original[offset:original.index(end, offset)]

    return "\n".join([
        "import Foundation",
        "enum AnkiEasydictField: String, CaseIterable {",
        extract("    case word\n", "    // MARK: Internal"),
        extract("    var tokenName:", "    var templateToken:"),
        "}",
        "enum AnkiTemplateRenderer {",
        extract("    static func render(", "    // MARK: Private"),
        extract("    private static func escapeHTML(", "\n}"),
        "}",
        extract("extension String {\n    fileprivate var trimmed:", "\n    fileprivate var nonEmpty:"),
        "}",
        """public func render(_ template: String, _ word: String, _ back: String, _ html: String) -> String {
            AnkiTemplateRenderer.render(template, values: [.word: word, .fullResult: back, .dictionaryHTML: html])
        }""",
    ])


def verify(work):
    oracle = work / "original"
    oracle.mkdir()
    (oracle / "Anki.swift").write_text(reference())
    bridge = oracle / "rust/anki-template"

    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", oracle, "Anki.swift", "--name", "anki-template", "--end-state", "scaffold")
    manifest = bridge / "Cargo.toml"
    manifest.write_text(manifest.read_text().replace("[dependencies]", '[dependencies]\nregex = "1"'))
    rows = []
    for template in ["{Word}", " {word} {Unknown}  ", "{WORD} {FullResult}", "{{word}}", "<b>{DictionaryHTML}</b>",
                     "{Phonetic}{Exchange}{Related}{Etymology}", "{Definition} {DictionaryText} {Translation}", "{word}{word}"]:
        for word in ["<b>&' \"", "a\r\nb\rc\nd", "字典", "🥑", "{FullResult}", ""]:
            rows.append({"fn": "render", "args": [template, word, "a&b\n", "<b>书</b>"]})
    inputs = work / "cases.jsonl"
    inputs.write_text("".join(json.dumps(row) + "\n" for row in rows))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "anki.rs", bridge / "src/port.rs")
    module = bridge / "src/port"
    module.mkdir(exist_ok=True)
    shutil.copy(HERE.parent / "src/anki_template.rs", module)
    subprocess.run(["cargo", "fmt", "--manifest-path", bridge / "Cargo.toml"], check=True)
    run("build", bridge)
    run("diff", bridge)
    run("gate", bridge)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="easydict-anki-") as work:
        verify(Path(work))
