"""Replay the original text normalizer, including its Swift RegexBuilder patterns."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SWIFT = HERE.parents[2] / "Easydict/Swift"


def verify(work):
    source = work / "reference"
    source.mkdir()
    patterns = SWIFT / "Utility/Extensions"
    files = [patterns / "CharacterSet/CharacterSet+Extension.swift",
             patterns / "Regex/Regex+Common.swift", patterns / "Regex/Regex+List.swift",
             SWIFT / "Service/Apple/AppleOCREngine/OCRTextNormalizer.swift", HERE / "normalize.swift"]
    # swiftc's default language mode requires explicit regex delimiters.
    reference = "\n".join(f.read_text() for f in files)
    for literal in [r"/\p{Han}+/", r"/\u{2026}/"]:
        reference = reference.replace(literal, "#" + literal + "#")
    (source / "Normalizer.swift").write_text(reference)

    def run(*args):
        subprocess.run(["rust-anything", *map(str,args)],check=True)

    bridge = source / "rust/ocr-normalizer"
    run("bridge", source, "Normalizer.swift", "--name", "ocr-normalizer", "--end-state", "scaffold")
    cargo = bridge / "Cargo.toml"
    cargo.write_text(cargo.read_text().replace("[dependencies]", '[dependencies]\nregex = "1"\nunicode-segmentation = "1"'))
    rows = [{"fn": "clean", "args": [s,lang]}
            for lang in ["zh-CN", "zh-TW", "ja", "en", "ko", "lo", "th", "km", "my", "lzh"]
            for s in ["Hello   •   world，this is a test—with   bad spacing…", "l'm ready!Are you?",
                      "hello   ,world.  Welcome", "你好,世界! (hello)", "1. First\n2. Second",
                      "https://easydict.app, a@b.com", "mail@example.org;v1.2.3", "a.map()......",
                      "10.99 192.168.1.1", "a\r\n b\n\n\n c", "123。你好，测试！", "3.14... 12:00",
                      "【日文】の（テスト）", "l love Easydict. don´t…", "C:/Users/file.txt"]]
    inputs = work / "inputs.jsonl"
    inputs.write_text("".join(json.dumps(r) + "\n" for r in rows))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "normalize.rs", bridge / "src/port.rs")
    module = bridge / "src/port"
    module.mkdir(exist_ok=True)
    shutil.copy(HERE.parent / "src/normalizer.rs", module)
    subprocess.run(["cargo","fmt","--manifest-path",cargo],check=True)
    run("build", bridge)
    run("diff", bridge)
    run("gate", bridge)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="easydict-normalizer-") as work:
        verify(Path(work))
