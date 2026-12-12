#!/usr/bin/env python3
"""Record the original Swift viewport calculation and compare the desktop's Rust function."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
PLATFORM = HERE.parent
SOURCE = PLATFORM.parents[1] / "Easydict"


def verify(work):
    work.mkdir(parents=True, exist_ok=True)
    source = work / "reference"
    source.mkdir()
    tolerance = re.search(r"EZLayoutGeometryTolerance_0_5\s*=\s*([\d.]+);", (SOURCE / "App/EZConst.h").read_text())
    if not tolerance:
        raise ValueError("Original geometry tolerance is missing")
    original = (SOURCE / "Swift/View/Window/QueryWindowStreamingGrowth.swift").read_text()
    (source / "Viewport.swift").write_text(original + "\nlet EZLayoutGeometryTolerance_0_5: CGFloat = " +
                                         tolerance.group(1) + "\n" + (HERE / "viewport.swift").read_text())
    bridge = source / "rust/query-viewport"
    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", source, "Viewport.swift", "--name", "query-viewport", "--end-state", "scaffold")
    inputs = work / "layout-inputs.jsonl"
    # Include both growth thresholds and both sides of the half-point tolerance.
    cases = ([available+delta, available, screen, cap, stage]
             for screen in (500, 900, 1080) for cap in (290, 720, 1000)
             for available in (100, screen*.4-.5, screen*.4, screen*.7, cap)
             for delta in (0, .49, .5, 1, 300) for stage in range(3))
    inputs.write_text("".join(json.dumps({"fn":"viewport", "args":case})+"\n" for case in cases))
    run("record", bridge, "--inputs", inputs)
    # Compile the exact production module as a sibling of the wire entry point.
    # OS integrations belong to a different verification unit.
    shutil.copy(PLATFORM / "src/layout.rs", bridge / "src/layout.rs")
    shutil.copy(HERE / "viewport.rs", bridge / "src/port.rs")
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
        with tempfile.TemporaryDirectory(prefix="easydict-layout-") as work:
            verify(Path(work))
