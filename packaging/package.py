"""Package a native Transio release build without publishing or installing it."""
import argparse
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import tarfile
import tempfile
import zipfile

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
    # Portable builds can also use this multi-size ICO for custom shortcuts.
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


def mac_bundle(staging, binary, server):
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
    version = os.environ.get("TRANSIO_VERSION", "0.1.0")
    info = {
        "CFBundleName": "Transio", "CFBundleDisplayName": "Transio",
        "CFBundleIdentifier": "com.ventpx.Transio", "CFBundleExecutable": "Transio",
        "CFBundleVersion": os.environ.get("GITHUB_RUN_NUMBER", "1"),
        "CFBundleShortVersionString": version.split("-", 1)[0],
        "CFBundleGetInfoString": f"Transio {version}", "CFBundlePackageType": "APPL",
        "CFBundleIconFile": "Transio", "LSMinimumSystemVersion": "13.0",
        "LSUIElement": True,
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


def package(args):
    target = args.target
    output = args.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        staging = Path(tmp)
        archive = staging / output.name
        if target == "macos":
            app = mac_bundle(staging, args.binary, args.server)
            subprocess.run(["ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", str(app), str(archive)], check=True)
        else:
            folder = staging / "Transio"
            folder.mkdir()
            suffix = ".exe" if target == "windows" else ""
            shutil.copy2(args.binary, folder / ("Transio.exe" if target == "windows" else "transio"))
            if args.server:
                shutil.copy2(args.server, folder / ("transio-server" + suffix))
            copy_documentation(folder)
            if target == "linux":
                shutil.copy2(ICONS / "Transio-512.png", folder / "transio.png")
                shutil.copy2(ROOT / "packaging/transio.desktop", folder / "transio.desktop")
                with tarfile.open(archive, "w:gz") as tar:
                    tar.add(folder, arcname=folder.name)
            else:
                (folder / "Transio.ico").write_bytes(windows_icon())
                shutil.copy2(ROOT / "packaging/Register-Transio.ps1", folder)
                with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zipped:
                    for file in sorted(folder.rglob("*")):
                        if file.is_file():
                            zipped.write(file, arcname=file.relative_to(staging))
        os.replace(archive, output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=("linux", "macos", "windows"), required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--server", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    package(parser.parse_args())
