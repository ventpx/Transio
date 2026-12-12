"""Package a native Easydict release build without publishing or installing it."""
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

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "Easydict/App/Assets.xcassets/white-black-icon.appiconset"


def mac_bundle(staging, binary, server):
    app = staging / "Easydict.app"
    contents = app / "Contents"
    programs = contents / "MacOS"
    resources = contents / "Resources"
    programs.mkdir(parents=True)
    resources.mkdir()
    shutil.copy2(binary, programs / "easydict-desktop")
    if server:
        shutil.copy2(server, programs / "easydict-server")
    items = []
    for code, file in [(b"icp4", "icon_16x16.png"), (b"icp5", "icon_32x32.png"),
                       (b"ic07", "icon_128x128.png"), (b"ic08", "icon_256x256.png"),
                       (b"ic09", "icon_512x512.png"), (b"ic10", "icon_512x512@2x.png")]:
        png = (ICONS / file).read_bytes()
        items.append(code + struct.pack(">I", 8 + len(png)) + png)
    icon = b"".join(items)
    (resources / "Easydict.icns").write_bytes(b"icns" + struct.pack(">I", len(icon) + 8) + icon)
    info = {
        "CFBundleName": "Easydict", "CFBundleDisplayName": "Easydict",
        "CFBundleIdentifier": "org.easydict.rust.desktop", "CFBundleExecutable": "easydict-desktop",
        "CFBundleVersion": "1", "CFBundleShortVersionString": "0.1.0", "CFBundlePackageType": "APPL",
        "CFBundleIconFile": "Easydict", "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True, "NSPrincipalClass": "NSApplication",
        "CFBundleURLTypes": [{"CFBundleURLName": "Easydict query", "CFBundleURLSchemes": ["easydict"]}],
    }
    with (contents / "Info.plist").open("wb") as stream:
        plistlib.dump(info, stream)
    shutil.copy2(ROOT / "LICENSE", resources / "LICENSE")
    subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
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
            folder = staging / "Easydict"
            folder.mkdir()
            suffix = ".exe" if target == "windows" else ""
            shutil.copy2(args.binary, folder / ("easydict-desktop" + suffix))
            if args.server:
                shutil.copy2(args.server, folder / ("easydict-server" + suffix))
            shutil.copy2(ROOT / "LICENSE", folder / "LICENSE")
            shutil.copy2(ROOT / "rust/README.md", folder / "README.md")
            if target == "linux":
                shutil.copy2(ICONS / "icon_256x256.png", folder / "easydict.png")
                shutil.copy2(ROOT / "rust/packaging/easydict.desktop", folder / "easydict.desktop")
                with tarfile.open(archive, "w:gz") as tar:
                    tar.add(folder, arcname=folder.name)
            else:
                shutil.copy2(ROOT / "rust/packaging/Register-Easydict.ps1", folder)
                with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as zipped:
                    for file in sorted(folder.iterdir()):
                        zipped.write(file, arcname=f"Easydict/{file.name}")
        os.replace(archive, output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=("linux", "macos", "windows"), required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--server", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    package(parser.parse_args())
