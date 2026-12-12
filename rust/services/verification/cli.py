"""Verify ACP event parsing and Codex thread isolation against Easydict's Swift sources."""
from pathlib import Path
import json
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SERVICE = HERE.parents[2] / "Easydict/Swift/Service"


def reference():
    acp = (SERVICE / "LLMCLI/CLIACPClient.swift").read_text()
    codex = (SERVICE / "Codex/CodexCLI.swift").read_text()
    return "\n".join([
        "import Foundation\nimport CoreFoundation",
        acp[acp.index("enum CLIACPParser {"):acp.index("    static func validatePromptCompletion(")],
        "}\nstruct CodexMCPIsolation {",
        codex[codex.index("    func acceptsThread("):codex.index("    func configuredServerNames(")],
        "}",
        r"""
        public func event(_ input: String, _ require: Bool) -> [String] {
            guard let frame = try? JSONSerialization.jsonObject(with: Data(input.utf8)) as? [String:Any],
                let method = frame["method"] as? String,
                let params = frame["params"] as? [String:Any] else { return [] }
            switch CLIACPParser.parseNotification(method:method, params:params, requireMessageID:require) {
                case .textDelta(let id, let text): return id == "active" ? ["text", text] : []
                case .unexpectedToolUse(let id): return id == "active" ? ["tool"] : []
                case .ignored: return []
            }
        }
        public func isolated(_ id: String, _ ephemeral: Bool, _ network: Bool, _ sandbox: String, _ policy: String) -> Bool {
            CodexMCPIsolation().acceptsThread([
                "thread": ["id":id, "ephemeral":ephemeral],
                "sandbox": ["networkAccess":network, "type":sandbox],
                "approvalPolicy":policy
            ])
        }
        """,
    ])


def verify(work):
    source = work / "reference"
    source.mkdir()
    (source / "Events.swift").write_text(reference())
    bridge = source / "rust/cli-events"

    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", source, "Events.swift", "--name", "cli-events", "--end-state", "scaffold")
    rows = []
    for session in ["active", "stale"]:
        for kind in ["tool_call", "tool_call_update", "agent_message_chunk", "agent_thought_chunk"]:
            for message_id in ["id", ""]:
                for content in [{"text": "你🥑\n好"}, {"type":"image", "text":"hidden"}, {"type":None,"text":"missing type"}, {"type":False,"text":"wrong type"}, {"type":"text", "text":""}]:
                    update = {"sessionUpdate":kind, "messageId":message_id, "content":content}
                    frame = {"method":"session/update", "params":{"sessionId":session, "update":update}}
                    for require in [True, False]:
                        rows.append({"fn":"event","args":[json.dumps(frame, ensure_ascii=False), require]})
    for ephemeral in [True, False]:
        for network in [True, False]:
            for sandbox in ["readOnly", "workspaceWrite"]:
                for policy in ["never", "on-request"]:
                    rows.append({"fn":"isolated","args":["session",ephemeral,network,sandbox,policy]})
    inputs = work / "events.jsonl"
    inputs.write_text("".join(json.dumps(row)+"\n" for row in rows))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "cli.rs", bridge / "src/port.rs")
    dest = bridge / "src/port"
    dest.mkdir(exist_ok=True)
    shutil.copy(HERE.parent / "src/cli/events.rs", dest)
    subprocess.run(["cargo", "fmt", "--manifest-path", bridge / "Cargo.toml"], check=True)
    run("build", bridge)
    run("diff", bridge)
    run("gate", bridge)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="easydict-cli-") as work:
        verify(Path(work))
