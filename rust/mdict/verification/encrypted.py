"""Build a redistributable MDict v2 Encrypted=2 fixture from sample.mdx.

Only the compressed keyword index is encrypted. Derive its key using the
original Swift digest so the fixture generator is independent of the Rust reader.
Run 'python3 encrypted.py > encrypted.mdx' to reproduce it on macOS.
"""
from pathlib import Path
from struct import pack, unpack_from
import subprocess
import sys
from zlib import adler32

HERE = Path(__file__).resolve().parent
DIGEST = HERE.parents[2] / "Easydict/Swift/Service/Dictionary/MDict/MDictReader/MDictRIPEMD128.swift"


def encrypted_fixture():
    source = (HERE / "sample.mdx").read_bytes()
    header_size = unpack_from(">I", source)[0]
    header = source[4:4 + header_size].decode("utf-16le")
    if not header.endswith("/>\0") or "Encrypted=" in header:
        raise ValueError("Expected the plain v2 fixture header")
    xml = (header[:-3] + ' Encrypted="2"/>\0').encode("utf-16le")

    # Skip XML length, XML, and checksum. The v2 header contains five 64-bit
    # counts/sizes, followed by its checksum, then the compressed index.
    body = bytearray(source[8 + header_size:])
    _, _, _, index_size, _ = unpack_from(">5Q", body)
    index = memoryview(body)[44:44 + index_size]
    key_material = bytes(index[4:8]) + bytes([0x95, 0x36, 0, 0])
    swift = DIGEST.read_text() + f"""
FileHandle.standardOutput.write(Data(ripemd128(Data({list(key_material)}))))
"""
    key = subprocess.check_output(["swift", "-"], input=swift.encode())
    if len(key) != 16:
        raise ValueError("Unexpected Swift RIPEMD-128 output")

    previous = 0x36
    for offset, byte in enumerate(index[8:]):
        value = byte ^ (offset & 0xff) ^ key[offset % 16] ^ previous
        previous = ((value << 4) | (value >> 4)) & 0xff
        index[8 + offset] = previous

    return pack(">I", len(xml)) + xml + pack("<I", adler32(xml)) + body


if __name__ == "__main__":
    sys.stdout.buffer.write(encrypted_fixture())
