"""Compare Apple Shortcuts locale tags and multilingual Vision priorities with Swift."""
import argparse
import itertools
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SRC = HERE.parents[2] / "Easydict/Swift/Service"


def verify(work):
    source = work / "reference"
    source.mkdir(parents=True)
    # Keep the production language picker raw values and original mapper calculations.
    # The adapter supplies the recorded preference order in place of reading live defaults.
    picker = (SRC / "Google/GoogleService+Language.swift").read_text()
    tags = re.findall(r'case \.(\w+): return "([^"]+)"', picker)
    tags.append(("classicalChinese", "lzh"))
    language = "\n".join(f'case {name} = "{tag}"' for name, tag in tags)
    mapper = (SRC / "Apple/AppleLanguageMapper.swift").read_text()
    shortcut = mapper[mapper.index("public func shortcutLanguageCode"):mapper.index("public func language(for")]
    ocr = mapper[mapper.index("func ocrRecognitionLanguageStrings"):mapper.index("func ocrRecognitionLocaleLanguages")]
    implementations = mapper[mapper.index("private let languageMap:"):]
    swift = "import Foundation\nenum Language: String {\n" + language + "\n}\n"
    swift += """
struct Mapper {
    let preferences: [Language]
""" + shortcut + ocr + implementations.replace("EZLanguageManager.shared().preferredLanguages", "preferences")
    swift += """
func shortcut(_ tag: String) -> String? {
    guard let language = Language(rawValue: tag) else { return nil }
    return Mapper(preferences: []).shortcutLanguageCode(for: language)
}

func vision(_ tag: String, _ preferences: [String], _ modern: Bool) -> String {
    let mapper = Mapper(preferences: preferences.compactMap(Language.init(rawValue:)))
    return mapper.ocrRecognitionLanguageStrings(for: Language(rawValue: tag) ?? .auto, isModernOCR: modern).joined(separator: "|")
}
"""
    (source / "Mapper.swift").write_text(swift)
    bridge = source / "rust/apple-tags"

    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", source, "Mapper.swift", "--name", "apple-tags", "--end-state", "scaffold")
    rows = [{"fn": "shortcut", "args": [tag]} for _, tag in tags]
    preferences = [[], ["zh-TW", "en"], ["ja", "zh-CN", "ja"], ["ca", "fr", "sv", "de"], ["pt", "pt-PT"]]
    for (_, tag), prefs, modern in itertools.product(tags, preferences, (False, True)):
        rows.append({"fn": "vision", "args": [tag, prefs, modern]})
    inputs = work / "tag-inputs.jsonl"
    inputs.write_text("".join(json.dumps(row) + "\n" for row in rows))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "apple_tags.rs", bridge / "src/port.rs")
    shutil.copy(HERE.parent / "src/apple_tags.rs", bridge / "src/tags.rs")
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
        with tempfile.TemporaryDirectory(prefix="easydict-apple-tags-") as work:
            verify(Path(work))
