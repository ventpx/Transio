"""Rebuild the Vapor reference from Xcode Debug products and verify the Rust HTTP port.

Run on a zh-Hans Mac after building Easydict Debug for testing and
`cargo build --locked --manifest-path rust/Cargo.toml -p easydict-server`.
Pass the matching DerivedData/Build/Products/Debug directory as the first argument.
All generated code, preference domains and new captures live in a disposable tree.
The shipped Rust server and both Rust recording drivers use src/routes.rs.
"""
import argparse
import json
import os
from pathlib import Path
import plistlib
import shlex
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
VAPOR = Path("Easydict/Swift/Feature/HTTPServer/Vapor")
CAPTURES = ("cases.jsonl", "rust-anything.json")

# Invoke the app module's actual configure function without starting AppKit,
# enabling the user's server or touching a running instance of Easydict.
SERVER = """
import Foundation
import Vapor
import Easydict

@main struct ReferenceServer {
    static func main() async throws {
        let app = try await Application.make(Environment(name: "development", arguments: ["Server"]))
        app.http.server.configuration.hostname = "127.0.0.1"
        app.http.server.configuration.port = Int(CommandLine.arguments[1])!
        try await Easydict.configure(app)
        try await app.execute()
        try await app.asyncShutdown()
    }
}
"""

# Rust Anything's Swift driver is synchronous. Capture the observable mutation
# of a fresh Application rather than trying to serialize the Application itself.
ADAPTER = """import Foundation
import Vapor
@testable import Easydict

public func NAME(_ method: String) -> [String] {
    let app = Application(.testing)
    defer { app.shutdown() }
    REGISTER
    return app.routes.all.filter { method.isEmpty || $0.method.rawValue == method }
        .map { $0.method.rawValue + " /" + $0.path.map { $0.description }.joined(separator: "/") }
        .sorted()
}
"""
CONFIGURE = """let done = DispatchSemaphore(value: 0)
    Task.detached {
        try! await Easydict.configure(app)
        done.signal()
    }
    done.wait()"""

PORT = """mod registration;
use registration::Method;

pub fn NAME(method: String) -> Result<Vec<String>, String> {
    let mut rows = registration::configure(Vec::new(), |mut rows, (verb, path, _)| {
        let name = match verb {
            Method::Get => "GET",
            Method::Post => "POST",
        };
        if method.is_empty() || method == name {
            rows.push(format!("{name} {path}"));
        }
        rows
    });
    rows.sort();
    Ok(rows)
}
"""


def build_reference(work, products):
    derived = products.parents[2]
    app = products / "Easydict-debug.app/Contents"
    checkouts = derived / "SourcePackages/checkouts"
    maps = derived / "Build/Intermediates.noindex/GeneratedModuleMaps"
    flags = ["swiftc", "-I", products, "-F", products, "-F", app / "Frameworks"]
    for directory in ("MacOS", "Frameworks"):
        flags += ["-Xlinker", "-rpath", "-Xlinker", app / directory]
    # Xcode generates Clang module maps for C targets. Swift compatibility
    # headers would mask the Swift modules compiled with @testable support.
    for module in [*maps.glob("*.modulemap"), *checkouts.glob("*/Sources/*/include/module.modulemap")]:
        if not module.with_name(module.stem + "-Swift.h").exists():
            flags += ["-Xcc", f"-fmodule-map-file={module}"]
    for headers in checkouts.glob("*Lumberjack*/Sources/*/include"):
        flags += ["-Xcc", f"-I{headers}"]
    flags += ["-Xcc", "-include", "-Xcc", "CoreGraphics/CoreGraphics.h",
              app / "MacOS/Easydict-debug.debug.dylib"]
    compiler = work / "reference-swiftc"
    compiler.write_text("#!/bin/sh\nexec " + shlex.join(map(str, flags)) + ' "$@"\n')
    compiler.chmod(0o700)
    contents = work / "Original.app/Contents"
    binary = contents / "MacOS/Server"
    binary.parent.mkdir(parents=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps(dict(
        CFBundleName="VaporOracle", CFBundleIdentifier="org.transio.vapor-oracle-local",
        CFBundleExecutable="Server", CFBundlePackageType="APPL", CFBundleVersion="1",
        CFBundleShortVersionString="1.0", CFBundleDevelopmentRegion="zh-Hans",
    )))
    for locale in (app / "Resources").glob("*.lproj"):
        shutil.copytree(locale, contents / "Resources" / locale.name)
    source = work / "Server.swift"
    source.write_text(SERVER)
    subprocess.run([compiler, "-parse-as-library", source, "-o", binary], check=True)
    return compiler, binary


def verify_routes(work, compiler, name, env):
    unit = VAPOR / (name + ".swift")
    (work / unit).parent.mkdir(parents=True, exist_ok=True)
    call = CONFIGURE if name == "configure" else "try! Easydict.routes(app)"
    (work / unit).write_text(ADAPTER.replace("NAME", name).replace("REGISTER", call))
    crate = Path("rust") / ("ra-http-" + name)
    inputs = "inputs.jsonl" if name == "configure" else "routes-in.jsonl"
    (work / inputs).write_text("".join(
        json.dumps({"fn": name, "args": [method]}) + "\n"
        for method in ("", "GET", "POST", "PATCH")
    ))

    def run(*args, environment=env):
        subprocess.run(["rust-anything", *args], cwd=work, env=environment, check=True)

    # --force accepts the unresolved Vapor dependency in the plan. Axum
    # implements its replacement. No gate or recording checks are disabled.
    run("bridge", ".", unit, "--name", crate.name, "--end-state", "scaffold", "--force")
    run("record", crate, "--count", "0", "--inputs", inputs,
        environment={**env, "SWIFTC": str(compiler)})
    source = work / crate / "src"
    (source / "port.rs").write_text(PORT.replace("NAME", name))
    (source / "port").mkdir()
    shutil.copyfile(HERE.parent / "src/routes.rs", source / "port/registration.rs")
    subprocess.run(["cargo", "fmt", "--manifest-path", work / crate / "Cargo.toml"], check=True)
    for stage in ("build", "diff", "gate"):
        run(stage, crate)
    for file in CAPTURES:
        if (work / crate / file).read_bytes() != (ROOT / crate / file).read_bytes():
            raise RuntimeError(f"changed capture in {crate / file}")


def query_flag_requests():
    # Preserve spelling (1e0 and 1.0 have the same decoded JSON value).
    values = ("null", "false", "[]", "{}", '"1"', "-1", "1.5", "1.0", "-0", "-0.0",
              "1e0", "1.000000000000000001", "1e-100", "1e400", "1e10", "0.5e1",
              "100.00000000", "0.99999999999999999999", "18446744073709551616")
    for i, value in enumerate(values):
        body = '{"text":"ok","targetLanguage":"en","serviceType":"MissingService","queryType":' + value + "}"
        yield json.dumps(dict(name=f"flags{i:02d}", method="POST", path="/translate",
                              headers={"Content-Type": "application/json"}, body=body))


def request_edge_cases():
    """Stable native Vapor diagnostics. Randomized NSError dictionary order is
    intentionally left out of byte-level comparisons for syntax-error positions."""
    def request(name, path, body, media="application/json"):
        headers = {"Content-Type": media} if media else {}
        if not isinstance(body, str):
            body = json.dumps(body)
        return json.dumps(dict(name=name, method="POST", path=path, headers=headers, body=body))

    for route in ("translate", "streamTranslate", "detect", "ocr"):
        path = "/" + route
        yield request(route + "-slash", path + "/", {})
        yield request(route + "-slashes", "/" + path + "//", {})
        for label, media in [("absent", None), ("xml", "application/xml"),
                             ("binary", "application/octet-stream"), ("plain", "text/plain"),
                             ("vendor", "application/vnd.api+json")]:
            yield request(route + "-" + label, path, {}, media)
        yield request(route + "-empty", path, "")
        yield request(route + "-incomplete", path, "{")
    for i, value in enumerate([' ', 'null', 'false', '1', '"text"', '[]', '{"text":',
                               '{"text":"ok",}', '{"text":"ok","text":12}', '{"text":1,"text":"ok"}']):
        yield request(f"root-{i}", "/detect", value)
    for i, image in enumerate([None, "", "dGVzdA==", False, [], {}]):
        yield request(f"image-{i}", "/ocr", {"imageData": image})
    base = dict(text="ok", sourceLanguage="en", targetLanguage="zh-Hans", serviceType="MissingService")
    for i, value in enumerate(["a", {}, [None], [10], ["valid", False]]):
        yield request(f"names-{i}", "/translate", dict(base, appleDictionaryNames=value))
    yield request("tuple", "/translate", ["ok", None, "en", "MissingService", None, None])
    for text in ("ok", ""):
        for flags in [0, 2, 3, 4]:
            yield request(f"mdict-{len(text)}-{flags}", "/translate",
                          dict(base, serviceType="MDict", text=text, queryType=flags))
    yield request("mdict-auto", "/translate", dict(base, serviceType="MDict", text="", sourceLanguage="und"))
    for i, (path, form) in enumerate([
        ("detect", "text=hello+world"), ("detect", "text=hello%20world"), ("detect", "text="),
        ("detect", "foo=42"), ("detect", "text=hello&text="), ("detect", "text=a%ZZ"),
        ("translate", "text=hello"), ("translate", "text=a&targetLanguage=en"),
        ("translate", "text=a&targetLanguage=en&serviceType=MissingService&queryType=3"),
        ("translate", "text=a&targetLanguage=en&serviceType=MissingService&queryType=xyz"),
        ("ocr", "imageData=dGVzdA%3D%3D"), ("ocr", "imageData=1,2,3"),
    ]):
        yield request(f"form-{i}", "/" + path, form, "application/x-www-form-urlencoded")


def multipart_requests():
    def request(name, route, parts, content_type="multipart/form-data; boundary=EasydictBoundary"):
        if isinstance(parts, str):
            body = parts
        else:
            rows = []
            for field, value, *file_name in parts:
                extra = f'; filename="{file_name[0]}"\r\nContent-Type: application/octet-stream' if file_name else ""
                rows.append(f'--EasydictBoundary\r\nContent-Disposition: form-data; name="{field}"{extra}\r\n\r\n{value}\r\n')
            body = ''.join(rows) + '--EasydictBoundary--\r\n'
        return json.dumps(dict(name="multipart-" + name, method="POST", path="/" + route,
                               headers={"Content-Type": content_type}, body=body))

    for path in ("detect", "ocr", "translate", "streamTranslate"):
        yield request(path + "-none", path, [])
        yield request(path + "-junk", path, "{}")
        yield request(path + "-missing", path, [("other", "ok")])
        yield request(path + "-no-boundary", path, [("text", "ok")], "multipart/form-data")
        yield request(path + "-empty", path, "")
    for i, parts in enumerate([
        [("text","hello world")], [("text","")], [("text","Hello","text.txt")],
        [("text","hello"),("text","")], [("text",""),("text","hello")],
        [("text[]","hello")], [("text[0]","hello")], [("text","文字识别与翻译")],
        [("text","This dictionary explains words.\r\nThe English text continues on a second line.")],
    ]):
        yield request(f"detect-{i}", "detect", parts)
    for i, parts in enumerate([
        [("imageData","test","sample.png")], [("imageData","dGVzdA==")], [("imageData","")],
        [("imageData","not-base64")], [("imageData[]","10"), ("imageData[]","20")],
        [("imageData[]","invalid")], [("imageData","1,2,3")], [("imageData","10"), ("imageData","20")],
    ]):
        yield request(f"ocr-{i}", "ocr", parts)
    base = [("text","hello"), ("targetLanguage","zh-Hans"), ("serviceType","MissingService")]
    for i, parts in enumerate([
        base, base[:1], base[:2], base + [("queryType","2")], base + [("queryType","-1")],
        base + [("queryType","bad")], base + [("queryType","")],
        base + [("appleDictionaryNames","english")],
        base + [("appleDictionaryNames[]","english")],
        base + [("appleDictionaryNames[0]","english")],
        base + [("appleDictionaryNames[2]","english")],base + [("queryType[]","2")],
        base + [("queryType","1.0")], base + [("queryType","123","q.txt")],
    ]):
        yield request(f"translate-{i}", "translate", parts)
    yield request("stream","streamTranslate",base)
    for i, mime in enumerate(['multipart/form-data; boundary="EasydictBoundary"',
                              'multipart/form-data; boundary=bad',
                              'multipart/form-data; charset=UTF-8; boundary=EasydictBoundary']):
        yield request(f"boundary-{i}", "detect", [("text","hello")], mime)
    for i, body in enumerate(['--EasydictBoundary', '--EasydictBoundary--',
        '--EasydictBoundary\r\nContent-Disposition: form-data; name="text"\r\n\r\nhello',
        '--EasydictBoundary\r\nBadHeader\r\n\r\ntest\r\n--EasydictBoundary--\r\n',
        '--EasydictBoundary\nContent-Disposition: form-data; name="text"\n\nhello\n--EasydictBoundary--\n']):
        yield request(f"malformed-{i}", "detect", body)


def verify_http(work, binary, rust_server, env):
    verification = work / "rust/server/verification"
    verification.mkdir(parents=True)
    for name in ("runner.py", "requests.jsonl"):
        shutil.copyfile(HERE / name, verification / name)
    (work / "easydict-server").symlink_to(rust_server)
    env = {**env, "EASYDICT_VAPOR_ORACLE": str(binary)}

    def app(*args):
        subprocess.run(["rust-anything", "app", *args], cwd=work, env=env, check=True)

    app("record", ".", "--http", "--no-traps", "--inputs", "rust/server/verification/requests.jsonl",
        "--normalize", "key-order", "--", "python3", "rust/server/verification/runner.py", "{port}")
    # The stream-only provider must fail on /translate before making an upstream request.
    command = "./easydict-server --port {port} --ollama-url http://127.0.0.1:1 --model local"
    app("replay", ".")
    app("replay", ".", "--build", command)
    captures = work / "rust/app-cases"
    saved = ROOT / "rust/app-cases"
    if (captures / "rust-anything.json").read_bytes() != (saved / "rust-anything.json").read_bytes():
        raise RuntimeError("The list of captured requests changed")
    # Replay the checked-in responses too. Swift may serialize object keys in
    # another order on each run, so comparing raw .body bytes is inappropriate.
    captures.rename(work / "fresh")
    shutil.copytree(saved, captures)
    app("replay", ".")
    app("replay", ".", "--build", command)

    # Re-record edge probes from Swift without touching the permanent HTTP corpus.
    captures.rename(work / "saved")
    for filename, rows in (("flags", query_flag_requests()),
                           ("content", request_edge_cases()),
                           ("multipart", multipart_requests())):
        path = filename + ".jsonl"
        (work / path).write_text("\n".join(rows) + "\n")
        app("record", ".", "--http", "--no-traps", "--inputs", path, "--normalize",
            "key-order", "--", "python3", "rust/server/verification/runner.py", "{port}")
        app("replay", ".")
        app("replay", ".", "--build", command)
        captures.rename(work / filename)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("products", type=Path)
    parser.add_argument("--server", type=Path, default=ROOT / "rust/target/debug/easydict-server")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="easydict-vapor-") as tmp:
        work = Path(tmp)
        home = work / "env/home"
        home.mkdir(parents=True)
        env = {**os.environ, "CFFIXED_USER_HOME": str(home)}
        compiler, binary = build_reference(work, args.products.resolve(strict=True))
        verify_http(work, binary, args.server.resolve(strict=True), env)
        for name in ("configure", "routes"):
            verify_routes(work, compiler, name, env)


if __name__ == "__main__":
    main()
