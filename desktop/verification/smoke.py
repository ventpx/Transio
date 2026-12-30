"""Launch the native GUI, query a bundled MDX and send a second query via the running instance."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time



def await_result(process, notebook, word, expected):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Desktop exited early with {process.returncode}")
        try:
            contents = notebook.read_text(encoding="utf-8")
        except FileNotFoundError:
            contents = ""
        except PermissionError:
            # Windows rejects reads while append_vocabulary holds its write lock.
            if sys.platform != "win32" or time.monotonic() >= deadline:
                raise
            contents = ""
        for line in contents.splitlines(keepends=True):
            if not line.endswith("\n"):
                continue
            row = json.loads(line)
            if row["text"] == word:
                assert row["translatedText"].strip() == expected, row
                print(f"MDict {word} OK")
                return
        time.sleep(0.2)
    raise RuntimeError(f"Desktop did not finish {word}")


def run(binary, work, sample):
    env = os.environ.copy()
    if sys.platform == "win32":
        # Known folders are resolved through Win32, independent of environment overrides.
        config = Path(env["APPDATA"]) / "ventpx/Transio/config"
    elif sys.platform == "darwin":
        env.update(HOME=str(work), CFFIXED_USER_HOME=str(work))
        config = work / "Library/Application Support/com.ventpx.Transio"
    else:
        env.update(XDG_CONFIG_HOME=str(work / "config"), XDG_RUNTIME_DIR=str(work / "runtime"))
        Path(env["XDG_RUNTIME_DIR"]).mkdir(mode=0o700)
        config = work / "config/transio"
    config.mkdir(parents=True, exist_ok=False)
    settings = config / "settings.json"
    settings.write_text(json.dumps(dict(
        google=False, youdao=False, system_dictionary=False, dictionaries=[str(sample)],
        notebook=str(work), source="en", target="zh-CN", options={"AutoUpdate": False},
    )), encoding="utf-8")
    try:
        process = subprocess.Popen([binary, "transio://query?text=book"], env=env)
        try:
            await_result(process, work / "words.jsonl", "book", "书")
            subprocess.run([binary, "transio://query?text=dictionary"], env=env, check=True, timeout=10)
            await_result(process, work / "words.jsonl", "dictionary", "a reference work")
        finally:
            process.terminate()
            process.wait(timeout=10)
    finally:
        if sys.platform == "win32":
            # This run exclusively created config (exist_ok=False). The app also
            # writes logs/desktop.log here, outside the temporary work directory.
            shutil.rmtree(config)
        else:
            settings.unlink()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        sample = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parents[2] / "mdict/tests/fixtures/sample.mdx"
        run(Path(sys.argv[1]).resolve(), Path(tmp), sample.resolve(strict=True))
