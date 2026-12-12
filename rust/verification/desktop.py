"""Replay desktop contracts from the pinned reference. No bridge enters the shipping app.

The ledger indexes a function by its source-relative filename and export name. For
unrepresentable types the public entry in the scratch target is a thin overload
calling the original in a sibling Swift file. A successful run keeps only the
unmodified bridge manifest and recording. Never rewrite an earlier recording.
"""
import argparse
import json
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUST = HERE.parent
ROOT = RUST.parent
SWIFT = ROOT / "Easydict/Swift"
PLATFORM = RUST / "platform"
DESKTOP = RUST / "desktop"
KEYS = ["serviceUsageStatus", "translation", "dictionary", "sentence", "AvailableModels",
        "validModels", "model", "API", "EndPoint", "name", "enableCustomPrompt", "systemPrompt",
        "userPrompt", "thinkTag", "enableStreaming", "ReasoningEffort", "CLIEffort"]


def run_unit(name, file, arguments, port, *, adapter=None, sibling=None, deps="", modules=None):
    name = "ra-" + name
    with tempfile.TemporaryDirectory(prefix=name + "-") as tmp:
        root = Path(tmp).resolve()
        relative = file.relative_to(ROOT)
        target = root / relative
        target.parent.mkdir(parents=True)
        if adapter is None:
            shutil.copy(file, target)
        else:
            target.write_text(adapter)
        if sibling:
            (target.parent / "Reference.swift").write_text(sibling)
        unit = root / "rust" / name

        def run(*args):
            subprocess.run(["rust-anything", *args], cwd=root, check=True)
        run("bridge", ".", relative, "--name", name, "--end-state", "scaffold")
        exports = json.loads((unit / "rust-anything.json").read_text())["exports"]
        assert {e["name"] for e in exports} == set(arguments)
        inputs = [{"fn": fn, "args": a} for fn, cases in arguments.items() for a in cases]
        (root / "inputs.jsonl").write_text("".join(json.dumps(i) + "\n" for i in inputs))
        run("record", "rust/" + name, "--count", "0", "--inputs", "inputs.jsonl")
        cargo = unit / "Cargo.toml"
        cargo.write_text(cargo.read_text().replace("[dependencies]", "[dependencies]\n" + deps))
        for path, original in (modules or {}).items():
            dest = unit / "src" / path
            dest.parent.mkdir(exist_ok=True, parents=True)
            shutil.copy(original, dest)
        (unit / "src/port.rs").write_text(port)
        subprocess.run(["cargo", "fmt", "--manifest-path", cargo], cwd=root, check=True)
        for cmd in ("build", "diff", "gate"):
            run(cmd, "rust/" + name)
        recorded = [json.loads(line) for line in (unit / "cases.jsonl").read_text().splitlines()]
        for entry in inputs:
            if not any(row.get("fn") == entry["fn"] and row.get("args") == entry["args"]
                       and not row.get("skip") for row in recorded):
                raise ValueError(f"{name} dropped {entry!r}")
        for fname in ("rust-anything.json", "cases.jsonl"):
            dest = RUST / name / fname
            if options.capture and not dest.exists():
                dest.parent.mkdir(exist_ok=True)
                shutil.copy(unit / fname, dest)
            if not dest.is_file() or dest.read_bytes() != (unit / fname).read_bytes():
                raise SystemExit(f"Missing or different {dest}. Review the reference and recording.")
        print(f"{name}: {len(recorded)} verified", flush=True)


def viewport():
    tol = re.search(r"EZLayoutGeometryTolerance_0_5\s*=\s*([\d.]+);",
                    (ROOT / "Easydict/App/EZConst.h").read_text()).group(1)
    source = (SWIFT / "View/Window/QueryWindowStreamingGrowth.swift").read_text()
    cases = [[h + d, h, screen, cap, stage] for screen in (500, 1080) for cap in (290, 720)
             for h in (100, screen * .4, screen * .7) for d in (0, .49, .5, 300) for stage in range(3)]
    run_unit("viewport", PLATFORM / "verification/viewport.swift", {"viewport": cases},
             (PLATFORM / "verification/viewport.rs").read_text(),
             sibling=source + "\nlet EZLayoutGeometryTolerance_0_5: CGFloat = " + tol,
             modules={"layout.rs": PLATFORM / "src/layout.rs"})


def clean():
    ext = SWIFT / "Utility/Extensions"
    files = [ext / "CharacterSet/CharacterSet+Extension.swift",
             ext / "Regex/Regex+Common.swift", ext / "Regex/Regex+List.swift",
             SWIFT / "Service/Apple/AppleOCREngine/OCRTextNormalizer.swift"]
    reference = "\n".join(f.read_text() for f in files)
    for literal in [r"/\p{Han}+/", r"/\u{2026}/"]:
        reference = reference.replace(literal, "#" + literal + "#")
    cases = [[s, lang] for lang in ["en", "zh-CN", "zh-TW", "ja", "ko", "lo", "th", "km", "my", "lzh"]
             for s in ["", "Hello   world！", "1. First\n2. Second", "l'm ready!Are you?",
                       "https://easydict.app, a@b.com", "a.b 12:34 0.98", "你好,世界! (hello)"]]
    run_unit("clean", PLATFORM / "verification/normalize.swift", {"clean": cases},
             (PLATFORM / "verification/normalize.rs").read_text(), adapter=reference+"\n"+(PLATFORM / "verification/normalize.swift").read_text(),
             deps='regex="1"\nunicode-segmentation="1"',
             modules={"port/normalizer.rs": PLATFORM / "src/normalizer.rs"})


def keys():
    defaults = """
import Foundation
protocol _DefaultsSerializable {}
extension Bool: _DefaultsSerializable {}
enum Defaults {
    struct Key<T> {
        let name: String
        init(_ name: String, default value: T) { self.name = name }
        init(_ name: String, _ value: () -> T) { self.name = name }
    }
}
struct ServiceType { let rawValue: String }
struct EZWindowType { let rawValue: Int }
"""
    for window in (True, False):
        fn = "windowConfigurationKey" if window else "serivceConfigurationKey"
        kind = "Window" if window else "Service"
        file = SWIFT / ("Feature/Configuration/" + kind + "ConfigurationKey.swift")
        sibling = defaults + file.read_text().replace("import Defaults", "").replace("@objc\n", "")
        if window:
            adapter = """
func windowConfigurationKey(_ input: Bool, _ index: Int) -> String {
    windowConfigurationKey(input ? .inputFieldCellVisible : .selectLanguageCellVisible,
        windowType: EZWindowType(rawValue:index), defaultValue: true).name
}
"""
            port = """mod keys;
pub fn window_configuration_key(input:bool,index:i64)->Result<String,String> {
    Ok(keys::window(input,index))
}
"""
            args = [[v, i] for v in [False, True] for i in [-1, 0, 1, 2]]
        else:
            adapter = """
func serivceConfigurationKey(_ provider: String, _ raw: String, _ identifier: String) -> String {
    guard let key = ServiceConfigurationKey(rawValue: raw) else { return "unknown" }
    return serivceConfigurationKey(key, serviceType: ServiceType(rawValue:provider),
        id: identifier, defaultValue:true).name
}
"""
            port = """mod keys;
pub fn serivce_configuration_key(provider:String,raw:String,identifier:String)->Result<String,String>{
    Ok(keys::service(&provider,&raw,&identifier))
}
"""
            # Inputs come exclusively from valid enum raw values. The full settings
            # suite separately exercises invalid values at the serialization boundary.
            args = [[s, k, i] for s in ["OpenAI", "Ollama", "DeepSeek", "CustomOpenAI"]
                    for k in KEYS for i in ["", "ID", "词典 🧑‍🏫", "3D4B07"]]
        # Compile only the implementation associated with this individual gate.
        original = (DESKTOP / "src/migration/keys.rs").read_text()
        key_code = original[original.index("pub fn window("):] if window else original[:original.index("pub fn window(")]
        port = port.replace("mod keys;", "mod keys {"+key_code+"}")
        run_unit("keys-" + kind.lower(), file, {fn: args}, port, sibling=sibling, adapter=adapter,
                 deps='unicode-segmentation="1"', modules=None)



def script():
    file = SWIFT / "Utility/AppleScript/AppleScriptTask.swift"
    source = file.read_text()
    # Keep the plain String overload verbatim. The Dictionary overload calls it.
    original = source[source.index("func appleScript(of shortcutName: String, inputText:"):
                      source.index("/// Builds the `Shortcuts Events` AppleScript used to run a shortcut from")]
    rust = (PLATFORM / "src/apple_script.rs").read_text().split("pub(crate) const NAME")[0]
    rust = rust.replace("fn apple_script(", "fn template(")
    port = rust + """
pub fn apple_script(name:String,text:String)->Result<String,String>{
    Ok(template(&name,&text))
}
"""
    args = [[name, data] for name in ["Easydict-Translate-V1.2.0", "本地翻译", ""]
            for data in ["", '"hello"', "a=b&c=d", "a\\b\\", "漢字 🦀", "a\nb\r\nc", "100%?", 'say "a"']]
    run_unit("script", file, {"appleScript": args}, port, adapter="import Foundation\n" + original)


def logging():
    file = ROOT / "Easydict/objc/MMKit/Log/MMLog.swift"
    # Capture calls at the CocoaLumberjack boundary. The actual Swift facade
    # chooses the DDLog entry, level and sync flag, including MMAssert(false).
    # Swift -O disables the debugger trap, while retaining the forced log call.
    source = file.read_text().replace("import CocoaLumberjackSwift", "import Foundation")
    source = source.replace("@inlinable\npublic func ", "static func ")
    stub = """
import Foundation
struct DDLog {}
enum DDLogLevel: String { case all, info }
enum MMManagerForLog { static func sharedDDLog() -> DDLog { DDLog() } }
var MMDefaultLogLevel = DDLogLevel.info
var MMDefaultLogAsyncEnabled = NSNumber(value: true)
var captured: [String] = []
func observe(_ mode: Bool) {
    captured = []
    MMDefaultLogLevel = mode ? .all : .info
    MMDefaultLogAsyncEnabled = NSNumber(value: !mode)
}
"""
    adapter = ""
    port = "mod event;\nuse event::{Kind,dispatch};\n"
    calls = {}
    for swift, rust, kind, level in [
        ("log", "log", "Verbose", "Verbose"), ("logInfo", "log_info", "Info", "Info"),
        ("logWarn", "log_warn", "Warn", "Warn"), ("logError", "log_error", "Error", "Error"),
        ("MMAssert", "mm_assert", "Assertion(ok)", None),
    ]:
        if level:
            stub += f"""
func DDLog{level}(_ text: String, level: DDLogLevel, file: StaticString, function: StaticString,
              line: UInt, asynchronous: Bool, ddlog: DDLog) {{
    captured = ["{kind.lower()}", text, level.rawValue, String(asynchronous),
                String(describing:file), String(describing:function), String(line)]
}}
"""
        condition = "" if level else "_ ok: Bool, "
        first = "" if level else "ok, "
        adapter += f"""
func {swift}({condition}_ message: String, _ debug: Bool) -> [String] {{
    observe(debug)
    Original.{swift}({first}message, file:"Test.swift", function:"probe()", line:42)
    return captured
}}
"""
        condition = "" if level else "ok:bool,"
        port += f"""
pub fn {rust}({condition}message:String, debug:bool)->Result<Vec<String>,String>{{
   let Some(e)=dispatch(Kind::{kind}, debug, &message, "Test.swift", "probe()", 42) else {{return Ok(vec![])}};
   Ok(vec![e.severity.into(),e.message.into(),e.level.into(),e.asynchronous.to_string(),e.file.into(),e.function.into(),e.line.to_string()])
}}
"""
        calls[swift] = [args + [text, mode] for args in ([[]] if level else [[True], [False]])
                        for text in ["", "sample", "line 1\nline 2", "日志 👩🏽‍💻", "%@%d", "a\\b"]
                        for mode in (True, False)]
    # A namespace prevents the Swift recorder from mistaking the void originals
    # and the returning observation overloads for two exports of the same name.
    original = source.replace("import Foundation", "")
    run_unit("log", file, calls, port,
             adapter="import Foundation\nenum Original {\n"+original+"\n}\n"+adapter,
             sibling=stub, modules={"port/event.rs": DESKTOP / "src/diagnostics/event.rs"})


if __name__ == "__main__":
    units = {fn.__name__: fn for fn in [viewport, clean, keys, script, logging]}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", action="store_true", help="Create missing snapshots only")
    parser.add_argument("--only", choices=units)
    options = parser.parse_args()
    for name, verify in units.items():
        if not options.only or options.only == name:
            verify()
