"""Package a native Transio release build without publishing or installing it."""
import argparse
import os
from pathlib import Path
import plistlib
import re
import shutil
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ICONS = ROOT / "desktop/assets"


def copy_documentation(destination):
    # Keep the README's relative links and icon usable in offline packages.
    for path in ("LICENSE", "README.md", "CONTRIBUTING.md", "docs/usage.md",
                 "docs/development.md", "docs/models.md", "docs/releases.md",
                 "server/README.md", "desktop/assets/Transio-128.png"):
        output = destination / path
        output.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / path, output)
    shutil.copy2(ROOT / "vendor/iced_tiny_skia/LICENSE", destination / "LICENSE-iced.txt")
    for project in ("capcap", "ScrollSnap"):
        shutil.copy2(ROOT / "desktop/src/capture" / f"LICENSE-{project}",
                     destination / f"LICENSE-{project}.txt")


def mac_icon(staging, output):
    # Let macOS encode the 16/32 pt 1x slots. Raw PNGs there can render as noise in Finder.
    iconset = staging / "Transio.iconset"
    iconset.mkdir()
    for points in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            pixels = points * scale
            source = "Transio.png" if pixels == 1024 else f"Transio-{pixels}.png"
            shutil.copyfile(ICONS / source, iconset / f"icon_{points}x{points}{suffix}.png")
    subprocess.run(["iconutil", "-c", "icns", "-o", output, iconset], check=True)


def windows_icon():
    sizes = [16, 32, 48, 64, 128, 256]
    offset = 6 + 16 * len(sizes)
    directory = [struct.pack("<HHH", 0, 1, len(sizes))]
    images = []
    for size in sizes:
        png = (ICONS / f"Transio-{size}.png").read_bytes()
        edge = size % 256  # 0 encodes a 256px edge in an ICO directory.
        directory.append(struct.pack("<BBBBHHII", edge, edge, 0, 0, 1, 32, len(png), offset))
        images.append(png)
        offset += len(png)
    return b"".join(directory + images)


def mac_bundle(staging, binary, server, version):
    app = staging / "Transio.app"
    contents = app / "Contents"
    programs = contents / "MacOS"
    resources = contents / "Resources"
    programs.mkdir(parents=True)
    resources.mkdir()
    shutil.copy2(binary, programs / "Transio")
    if server:
        shutil.copy2(server, programs / "transio-server")
    mac_icon(staging, resources / "Transio.icns")
    info = {
        "NSHumanReadableCopyright": "© ventpx",
        "CFBundleName": "Transio", "CFBundleDisplayName": "Transio",
        "CFBundleIdentifier": "com.ventpx.Transio", "CFBundleExecutable": "Transio",
        "CFBundleVersion": os.environ.get("GITHUB_RUN_NUMBER", "1"),
        "CFBundleShortVersionString": version.split("-", 1)[0],
        "CFBundleGetInfoString": f"Transio {version}", "CFBundlePackageType": "APPL",
        "CFBundleIconFile": "Transio", "LSMinimumSystemVersion": "13.0",
        "LSUIElement": True,
        "NSAppleEventsUsageDescription": "Open the selected Finder image for annotation when you invoke Capture. 原图不会被修改。",
        "NSHighResolutionCapable": True, "NSPrincipalClass": "NSApplication",
        "CFBundleURLTypes": [{"CFBundleURLName": "Transio query", "CFBundleURLSchemes": ["transio"]}],
    }
    with (contents / "Info.plist").open("wb") as stream:
        plistlib.dump(info, stream)
    copy_documentation(resources)
    # Keep signing opt-in. Reusing a development identity lets macOS match
    # privacy permissions across builds instead of matching a single code hash.
    identity = os.environ.get("TRANSIO_MACOS_SIGN_IDENTITY", "-")
    sign = ["codesign", "--force", "--sign", identity]
    if server and identity != "-":
        subprocess.run([*sign, str(programs / "transio-server")], check=True)
    subprocess.run([*sign, str(app)], check=True)
    return app


def mac_installer(staging, binary, server, version, output):
    app = mac_bundle(staging, binary, server, version)
    image = staging / "image"
    image.mkdir()
    app.rename(image / app.name)
    (image / "Applications").symlink_to("/Applications")
    subprocess.run(["hdiutil", "create", "-volname", "Transio", "-fs", "HFS+",
                    "-srcfolder", image, "-format", "UDZO", output], check=True)
    subprocess.run(["hdiutil", "verify", output], check=True)


def windows_installer(staging, binary, server, version, output):
    compiler = shutil.which("makensis")
    if not compiler:
        compiler = Path(os.environ.get("ProgramFiles(x86)", "")) / "NSIS/makensis.exe"
        if not compiler.is_file():
            raise SystemExit("NSIS 3 is required to build the Windows installer.")
    payload = staging / "payload"
    payload.mkdir()
    shutil.copy2(binary, payload / "Transio.exe")
    if server:
        shutil.copy2(server, payload / "transio-server.exe")
    copy_documentation(payload)
    (payload / "Transio.ico").write_bytes(windows_icon())

    # Only remove files installed by Transio. Leave user-created files in place.
    with (staging / "uninstall-files.nsh").open("w", encoding="utf-8-sig") as script:
        for path in sorted(payload.rglob("*"), reverse=True):
            relative = str(path.relative_to(payload)).replace("/", "\\")
            command = "RMDir" if path.is_dir() else "Delete"
            script.write(f'{command} "$INSTDIR\\{relative}"\n')
    shutil.copy2(ROOT / "packaging/windows.nsi", staging)
    flag = "/" if os.name == "nt" else "-"
    subprocess.run([compiler, flag + "V2", flag + "INPUTCHARSET", "UTF8",
                    flag + "DVERSION=" + version,
                    flag + "DNUMERIC_VERSION=" + version.split("-", 1)[0],
                    "windows.nsi"], cwd=staging, check=True)
    (staging / "Transio-Setup.exe").rename(output)


def linux_installer(staging, binary, server, version, output):
    if subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip() != "amd64":
        raise SystemExit("The Linux installer currently targets amd64.")
    root = staging / "package"
    programs = root / "usr/bin"
    share = root / "usr/share"
    icons = share / "icons/hicolor/512x512/apps"
    for directory in (root / "DEBIAN", programs, share / "applications", icons):
        directory.mkdir(parents=True)
    for source, name in ((binary, "transio"), (server, "transio-server")):
        if source:
            shutil.copy2(source, programs / name)
            (programs / name).chmod(0o755)
    shutil.copy2(ROOT / "packaging/transio.desktop", share / "applications")
    shutil.copy2(ICONS / "Transio-512.png", icons / "transio.png")
    copy_documentation(share / "doc/transio")

    # Debian sorts '~' before the matching stable release.
    deb_version = version.replace("-preview.", "~preview.")
    control = f"""Package: transio
Version: {deb_version}
Architecture: amd64
Section: utils
Priority: optional
Maintainer: ventpx <ventpx@users.noreply.github.com>
Homepage: https://github.com/ventpx/Transio
Depends: libc6 (>= 2.39), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libx11-xcb1, libxi6, libxrandr2, libxcursor1, libwayland-client0, libasound2t64 | libasound2
Recommends: pkexec, tesseract-ocr, tesseract-ocr-eng, espeak-ng, xdg-utils, xclip, wl-clipboard
Description: Desktop translator and dictionary
 Translate selected text and screenshots, look up words in local dictionaries
 and access translation services through a local HTTP API.
"""
    (root / "DEBIAN/control").write_text(control, encoding="utf-8")
    subprocess.run(["dpkg-deb", "--root-owner-group", "--build", root, output], check=True)


INSTALLERS = {
    "macos": (".dmg", mac_installer),
    "windows": (".exe", windows_installer),
    "linux": (".deb", linux_installer),
}


def package(args):
    version = os.environ.get("TRANSIO_VERSION", "0.1.0")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-preview\.[1-9][0-9]*)?", version):
        raise SystemExit("Expected TRANSIO_VERSION=X.Y.Z or X.Y.Z-preview.N")
    extension, installer = INSTALLERS[args.target]
    output = args.output.resolve()
    if output.suffix.lower() != extension:
        raise SystemExit(f"Expected a {extension} output for {args.target}")
    if output in (args.binary.resolve(), args.server.resolve() if args.server else None):
        raise SystemExit("The installer must use a different path from its inputs.")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        staging = Path(tmp)
        result = staging / ("Transio" + extension)
        installer(staging, args.binary, args.server, version, result)
        os.replace(result, output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=INSTALLERS, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--server", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    package(parser.parse_args())
