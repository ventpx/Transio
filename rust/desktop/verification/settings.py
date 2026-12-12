"""Compile the original key functions, replacing only the Defaults storage sink."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[2] / "Easydict/Swift/Feature/Configuration"


def verify(work):
    source = work / "original"
    source.mkdir()
    original = """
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
    for name in ["WindowConfigurationKey", "ServiceConfigurationKey"]:
        code = (SOURCE / (name + ".swift")).read_text()
        original += code.replace("import Defaults", "").replace("@objc\n", "")
    original += """
func window(_ input: Bool, _ index: Int) -> String {
    windowConfigurationKey(input ? .inputFieldCellVisible : .selectLanguageCellVisible,
        windowType: EZWindowType(rawValue:index), defaultValue: true).name
}

func service(_ provider: String, _ raw: String, _ identifier: String) -> String {
    guard let key = ServiceConfigurationKey(rawValue:raw) else { return "unknown" }
    return serivceConfigurationKey(key, serviceType: ServiceType(rawValue:provider),
        id: identifier, defaultValue:true).name
}
"""
    (source / "Keys.swift").write_text(original)
    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)
    unit = source / "rust/settings-keys"
    run("bridge", source, "Keys.swift", "--name", "settings-keys", "--end-state", "scaffold")
    keys = ["serviceUsageStatus","translation","dictionary","sentence","AvailableModels",
            "validModels","model","API","EndPoint","name","enableCustomPrompt","systemPrompt",
            "userPrompt","thinkTag","enableStreaming","ReasoningEffort","CLIEffort"]
    cases = [{"fn":"service", "args":[name,key,uid]} for name in ["OpenAI","Ollama","DeepSeek","CustomOpenAI"]
             for key in keys for uid in ["","ID","词典 🧑‍🏫","3D4B07"]]
    cases += [{"fn":"window", "args":[input_,index]} for input_ in [True,False] for index in [-1,0,1,2]]
    inputs = work / "inputs.jsonl"
    inputs.write_text("".join(json.dumps(row)+"\n" for row in cases))
    run("record", unit, "--inputs", inputs)
    cargo = unit / "Cargo.toml"
    cargo.write_text(cargo.read_text().replace("[dependencies]", '[dependencies]\nunicode-segmentation="1"'))
    (unit / "src/port").mkdir(exist_ok=True)
    shutil.copy(HERE.parent / "src/migration/keys.rs", unit / "src/port/keys.rs")
    (unit / "src/port.rs").write_text("""
mod keys;
pub fn window(input:bool,index:i64)->Result<String,String> {Ok(keys::window(input,index))}
pub fn service(provider:String,raw:String,identifier:String)->Result<String,String> {
    Ok(if matches!(raw.as_str(), """+" | ".join(map(json.dumps,keys))+""") {
        keys::service(&provider,&raw,&identifier)
    }else{ "unknown".into() })
}
""")
    subprocess.run(["cargo", "fmt", "--manifest-path", cargo],check=True)
    run("build", unit)
    run("diff", unit)
    run("gate", unit)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="easydict-settings-") as work:
        verify(Path(work))
