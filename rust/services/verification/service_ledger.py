"""Run Swift service contracts, compare to production Rust, and verify the saved recordings.

The Swift wire format cannot carry project enums, HTTPHeaders, or ChatMessage.
The temporary source tree preserves the original file names. Original functions
live in a namespace with primitive overloads for the dispatcher. The wrappers
only flatten the results. The CLI generates both files in each ra-service-*.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SERVICE = Path("Easydict/Swift/Service")
SRC = HERE.parent / "src"


def section(path, start, end):
    source = (ROOT / SERVICE / path).read_text()
    return source[source.index(start):source.index(end, source.index(start))]


def chat():
    path = "OpenAI/ChatMessage.swift"
    methods = section(path, "func systemMessage", "// MARK: - ChatMessage")
    types = section(path, "struct ChatMessage", "// MARK: - AIToolType")
    prompts = section("OpenAI/StreamService+Prompt.swift", "extension StreamService {", "// MARK: Translation Messages")
    code = """
import Foundation
enum EZQueryTextType { case translation, dictionary, sentence }
struct StreamService {}
""" + prompts + "}\n" + types + "\nenum Original {\n" + methods.replace("func ", "static func ") + """
}
public func systemMessage(_ mode: Int) -> [String] {
    let message = Original.systemMessage(queryType: mode == 2 ? .dictionary : (mode == 4 ? .sentence : .translation))
    return [message.role.rawValue, message.content]
}
public func chatMessagePair(_ question: String, _ answer: String) -> [String] {
    Original.chatMessagePair(userContent: question, assistantContent: answer).flatMap { [$0.role.rawValue, $0.content] }
}
"""
    cases = [("systemMessage", [n]) for n in [1, 2, 4]]
    cases += [("chatMessagePair", [q, a]) for q, a in [
        ("", ""), ("void", "空的"), ("Swift language", "Swift 语言"),
        ("\n\t", "  a  "), ("\u0301a🍎", "e\u0301"), ("user:", "assistant:"),
        ('"x"\nnext', "中\n日"), ("مرحبا", "hello"), ("🧑🏾‍💻", "💬"),
    ]]
    return path, code, cases, ["prompts/chat.rs"], ""


def claude():
    path = "ClaudeCode/ClaudeCodeParser.swift"
    parser = (ROOT / SERVICE / path).read_text()
    error = section("ClaudeCode/ClaudeCodeService.swift", "enum ClaudeCodeError:", "// MARK: - ClaudeCodeService")
    clean = section("LLMCLI/CLIEnvironment.swift", "    static func cleanedStderr(", "    // MARK: Private")
    first = parser.index("func parseClaudeCodeError(")
    last = parser.index("// MARK: - Private helpers", first)
    code = parser[:first] + "enum Original {\nstatic " + parser[first:last] + "}\n" + parser[last:]
    code += error + "\nenum CLIEnvironment {\n" + clean + """
}
public func parseClaudeCodeError(_ stdout: String, _ stderr: String) -> [String] {
    switch Original.parseClaudeCodeError(fromStdout: stdout, stderr: stderr) {
    case .notInstalled: return ["notInstalled"]
    case .notLoggedIn: return ["notLoggedIn"]
    case .quotaExceeded(let message): return ["quotaExceeded"] + (message.map { [$0] } ?? [])
    case .cliError(let message): return ["cliError", message]
    }
}
"""
    def result(text):
        return json.dumps({"type":"result", "is_error":True, "result":text}, ensure_ascii=False)
    limit = '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}'
    auth = '{"type":"result","is_error":true,"result":"Invalid API key · Fix external API key"}'
    stdout = ["", "not-json", auth, limit, result(" unknown failure "), result("已用完 quota"),
              '{"type":"assistant","error":"authentication_failed","message":{"content":[{"type":"text","text":"sign in"}]}}',
              '{"type":"assistant","error":"quota","message":{"content":[{"type":"image"},{"type":"text","text":"Try tomorrow."}]}}',
              '{"type":"assistant","error":"quota","message":{"content":[{"type":"text","text":" "}]}}',
              '{"type":"result","is_error":false,"result":"not logged in"}',
              '{"type":"result","is_error":"true","result":"not logged in"}',
              '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"quota"}},"error":"unauthorized"}',
              '{"type":"result","error":"quota","is_error":true,"result":"Plan limit"}',
              limit+"\n"+auth, auth+"\n"+result("quota"), result("first")+"\n"+result("second"),
              result("first")+"\n"+limit+"\n"+result("rate limit"), limit+"\n"+result("first")]
    stderr = ["", "  provider error  ", "MallocStackLogging unauthorized\n cleaned error  ",
              "Not Logged In", "Please run /login", "authentication failed", "not authenticated",
              "UNAUTHORIZED", "Quota", "Usage Limit", "Rate limit"]
    cases = [("parseClaudeCodeError", [out, err]) for out in stdout for err in stderr]
    return path, code, cases, ["cli/claude.rs"], ""


def volcano():
    path = "Volcano/VolcanoSigning.swift"
    signing = section(path, "func volcanoSigning(", "// swiftlint:enable function_parameter_count")
    code = """
import CryptoKit
import Foundation
typealias Parameters = [String: Any]
struct HTTPHeaders {
    var values: [String: String] = [:]
    mutating func add(name: String, value: String) { values[name] = value }
}
struct Original {
    let instant: Foundation.Date
    // The original getXDate calls Date(). Pin just the clock for this recording.
    func Date() -> Foundation.Date { instant }
""" + signing + """
}
public func volcanoSigning(_ epoch: Int, _ body: [String], _ host: String) -> [String] {
    let original = Original(instant: Foundation.Date(timeIntervalSince1970: Double(epoch)))
    let headers = original.volcanoSigning(accessKeyId: "sample", secretAccessKey: "fixture",
        host: host, uri: "/", queryString: "Action=TranslateText&Version=2020-06-01",
        region: "cn-north-1", service: "translate", parameters: ["TextList": body])
    return headers.values.sorted { $0.key < $1.key }.flatMap { [$0.key, $0.value] }
}
"""
    # A single key keeps Foundation's dictionary order deterministic. The
    # translation client signs exactly the same bytes it sends to the API.
    cases = [("volcanoSigning", [epoch, body, host])
             for epoch in (0, 1709164799, 1709164800, 1797110582)
             for body in ([], [""], ["hello"], ["𠮷", "词典"], ['"word"\t\n'], ["a/b", "x\\y"])
             for host in ("translate.volcengineapi.com", "https://translate.volcengineapi.com")]
    return path, code, cases, ["signed/volcano.rs"], 'chrono="0.4"\nhmac="0.12"\nsha2="0.10"\nhex="0.4"'


def verify(work, unit, save):
    path, code, cases, files, deps = unit()
    name = "ra-service-" + unit.__name__
    root = work / name
    source = root / SERVICE / path
    source.parent.mkdir(parents=True)
    source.write_text(code)
    bridge = root / "rust" / name
    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], cwd=root, check=True)

    run("bridge", ".", source.relative_to(root), "--name", name, "--end-state", "scaffold")
    inputs = root / "inputs.jsonl"
    inputs.write_text("".join(json.dumps({"fn":fn, "args":args})+"\n" for fn,args in cases))
    run("record", bridge, "--count", "0", "--inputs", inputs.name)
    cargo = bridge / "Cargo.toml"
    cargo.write_text(cargo.read_text().replace("[dependencies]", "[dependencies]\n" + deps))
    shutil.copy(HERE / (name + ".rs"), bridge / "src/port.rs")
    for file in files:
        target = bridge / "src/port" / (Path(file).name)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(SRC / file, target)
    subprocess.run(["cargo", "fmt", "--manifest-path", cargo], check=True)
    run("build", bridge)
    run("diff", bridge)
    run("gate", bridge)
    saved = ROOT / "rust" / name
    for filename in ("rust-anything.json", "cases.jsonl"):
        recorded = bridge / filename
        destination = saved / filename
        if save and not destination.exists():
            saved.mkdir(exist_ok=True)
            shutil.copyfile(recorded, destination)
        if destination.read_bytes() != recorded.read_bytes():
            raise SystemExit(f"Review changed recording {name}/{filename}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--save-new", action="store_true", help="Save missing recordings. Existing files are never overwritten.")
    parser.add_argument("--work-dir", type=Path)
    parser.add_argument("--unit", choices=["chat", "claude", "volcano"])
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="easydict-service-") as tmp:
        work = args.work_dir.resolve() if args.work_dir else Path(tmp)
        for unit in (chat, claude, volcano):
            if args.unit is None or args.unit == unit.__name__:
                verify(work, unit, args.save_new)
