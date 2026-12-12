#!/usr/bin/env python3
"""Record the original providers' language tags with Rust Anything, then replay Rust."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

SERVICES = Path(__file__).resolve().parents[1]
SWIFT = SERVICES.parents[1] / "Easydict/Swift/Service"
PROVIDERS = ("Caiyun", "Doubao", "Ali", "Volcano")


def verify(work):
    work.mkdir(parents=True, exist_ok=True)
    # Production identifiers used by the desktop's source/target pickers.
    mapping = re.findall(r'case \.(\w+): return "([^"]+)"',
                         (SWIFT / "Google/GoogleService+Language.swift").read_text())
    cases = [f'case {name} = "{tag}"' for name, tag in mapping]
    # Classical Chinese is referenced by the Volcano adapter and is absent from the picker.
    cases.append('case classicalChinese = "lzh"')
    swift = "enum Language: String {\n" + "\n".join(cases) + r"""
        var isChinese: Bool { self == .simplifiedChinese || self == .traditionalChinese }
    }
    struct EZLanguageManager {
        static func shared() -> Self { Self() }
        func onlyContainsChineseLanguages(_ languages: [Language]) -> Bool {
            languages.allSatisfy { $0.isChinese }
        }
    }
    let tag = CommandLine.arguments.dropFirst().first ?? ""
    if let language = Language(rawValue: tag) {
        let values = [CaiyunTranslateType.supportLanguagesDictionary[language],
                      DoubaoTranslateType.supportLanguagesDictionary[language],
                      AliTranslateType.supportLanguagesDictionary[language],
                      VolcanoTranslateType.supportLanguagesDictionary[language]]
        print(values.map { $0 ?? "-" }.joined(separator: "|"))
    } else {
        print("-|-|-|-")
    }
    """
    (work / "main.swift").write_text(swift)
    originals = [SWIFT / name / (name + "TranslateType.swift") for name in PROVIDERS]
    subprocess.run(["swiftc", *originals, "main.swift", "-o", "original"], cwd=work, check=True)

    port = f'#[path={json.dumps(str(SERVICES / "src/tags.rs"))}] mod tags;\n' + r"""
    fn main() {
        let arg = std::env::args().nth(1).unwrap_or_default();
        let values = [tags::caiyun(&arg), tags::doubao(&arg), tags::alibaba(&arg), tags::volcano(&arg)];
        println!("{}", values.map(|v| v.unwrap_or("-")).join("|"));
    }
    """
    (work / "adapter.rs").write_text(port)
    subprocess.run(["rustc", "--edition", "2024", "-A", "dead_code",
                    "adapter.rs", "-o", "port"], cwd=work, check=True)
    rows = [{"name": "language-" + tag, "args": [tag]} for _, tag in mapping]
    rows.append({"name": "unsupported", "args": ["und"]})
    (work / "inputs.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
    subprocess.run(["rust-anything", "app", "record", ".", "--inputs", "inputs.jsonl",
                    "--no-traps", "--", "./original"], cwd=work, check=True)
    subprocess.run(["rust-anything", "app", "replay", ".", "--build", "./port"],
                   cwd=work, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, help="retain recordings and replay report")
    args = parser.parse_args()
    if args.work_dir:
        verify(args.work_dir.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="easydict-language-tags-") as path:
            verify(Path(path))
