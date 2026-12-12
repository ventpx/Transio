#!/usr/bin/env python3
"""Build an isolated Swift oracle and replay it against the shipped Rust library."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
sys.dont_write_bytecode = True
from fixture import create_media_dictionary

HERE = Path(__file__).resolve().parent
CRATE = HERE.parent
SOURCE = CRATE.parents[1] / "Easydict/Swift/Service/Dictionary/MDict"


def verify(work):
    oracle = work / "oracle"
    oracle.mkdir(parents=True)
    # Include the real implementations in the bridged unit. This also lets the
    # size check and the source fingerprint cover exactly what Swift executes.
    for source in (SOURCE / "MDictReader").glob("*.swift"):
        if source.name != "MDictRIPEMD128.swift":
            shutil.copy(source, oracle)
    shutil.copy(SOURCE / "MDictDictionary.swift", oracle)
    shutil.copy(HERE / "Support.swift", oracle)
    parts = [
        (SOURCE / "MDictReader/MDictRIPEMD128.swift").read_text(),
        (SOURCE / "MDictSearchIndex.swift").read_text(),
        (HERE / "Adapter.swift").read_text(),
    ]
    (oracle / "Adapter.swift").write_text("\n".join(parts))
    bridge = oracle / "rust/mdict-verification"
    def cli(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True, cwd=work)
    cli("bridge", oracle, "Adapter.swift", "--name",
        "mdict-verification", "--end-state", "scaffold")
    manifest = bridge / "Cargo.toml"
    manifest.write_text(manifest.read_text().replace(
        "[dependencies]", '[dependencies]\neasydict-mdict = { path = '
        + json.dumps(str(CRATE)) + ' }'))
    inputs = work / "inputs.jsonl"
    names = ["", "cats", "classes", "studies", "running", "fittest", "happiest",
             "stopped", "hopping", "  studied  ", "s", "ßes", "e\u0301s", "👍🏽ies"]
    vectors = [list(s.encode()) for s in ["", "a", "abc"]]
    vectors += [[i % 256 for i in range(n)] for n in
                [1, 15, 16, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 256, 1024]]
    rows = [{"fn": "digestBytes", "args": [v]} for v in vectors]
    rows += [{"fn": "inflectedForms", "args": [s]} for s in names]
    queries = ["", "book", " BOOKS ", "Book", "jogging", "cycle", "orphan",
               "loop", "bo", "booo", "语言", "cafe\u0301", "ctionar", "unrelated word"]
    fixture = str(HERE / "sample.mdx")
    rows += [{"fn": "lookupSample", "args": [s, fixture]} for s in queries]
    rows.append({"fn": "lookupSample", "args": ["book", str(work / "missing.mdx")]})
    resource_keys = ["", "media/word.wav", r"\media\word.wav", "style.css?build=1",
                     "img/pixel%20icon.gif#first", "img/pixel icon.gif", "img/no.gif",
                     "../style.css", "img/pixel%ZZ%20icon.gif"]
    rows += [{"fn":"lookupResourceSample", "args":[key, fixture]} for key in resource_keys]
    media, terms = create_media_dictionary(work)
    rows += [{"fn": "lookupSample", "args": [term, str(media)]} for term in terms]
    inputs.write_text("".join(json.dumps(r) + "\n" for r in rows))
    cli("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "port.rs", bridge / "src/port.rs")
    cli("build", bridge)
    cli("diff", bridge)
    cli("gate", bridge)
    golden = HERE / "baseline.jsonl"
    current = portable_cases(bridge / "cases.jsonl", fixture)
    if golden.read_text() != current:
        raise SystemExit("Swift behavior changed. Compare cases.jsonl with verification/baseline.jsonl.")


def portable_cases(recording, fixture):
    """Project the generated adapter cases onto inputs to the Rust public API."""
    cases = {}
    for line in recording.read_text().splitlines():
        row = json.loads(line)
        args = row["args"]
        if row["fn"] == "digestBytes" and row["ok"] is None:
            continue  # Out-of-range integers never reach a Rust byte slice.
        if row["fn"] in {"lookupSample", "lookupResourceSample"}:
            if args[1] != fixture:
                continue  # Only paths to the redistributable sample travel with the test.
            args = [args[0]]
        case = {"fn": row["fn"], "args": args, "ok": row["ok"]}
        cases[json.dumps([row["fn"], args])] = case
    return "".join(json.dumps(case, ensure_ascii=False, separators=(",", ":")) + "\n"
                   for case in cases.values())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work-dir", type=Path, help="write evidence into a new directory")
    args = parser.parse_args()
    if args.work_dir:
        verify(args.work_dir.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="easydict-mdict-") as directory:
            verify(Path(directory))
