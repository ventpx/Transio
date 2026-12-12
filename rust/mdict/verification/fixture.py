"""Write a small MDict v2 file with Unicode, aliases and duplicate records."""
from pathlib import Path
from struct import pack
from zlib import adler32, compress


def create_dictionary(path):
    entries = sorted([
        ("book", "<p>书</p>"), ("books", "@@@LINK=book"), ("books", "<p>Volume</p>"),
        ("jog", "to run"), ("orphan", "@@@LINK=boook"), ("cycle", "@@@LINK=loop"),
        ("loop", "@@@LINK=cycle"), ("语言", "language"), ("café", "coffee"),
        ("dictionary", "a reference work"),
    ], key=lambda row: row[0])
    write_file(path, entries, False)


def write_file(path, entries, resources):
    header = ('<Dictionary GeneratedByEngineVersion="2.0" RequiredEngineVersion="2.0" '
              'Title="Easydict Test" Format="Html" Encoding="UTF-8" KeyCaseSensitive="No"/>')
    if resources:
        header = '<Library_Data GeneratedByEngineVersion="2.0" RequiredEngineVersion="2.0" Encoding="UTF-16" KeyCaseSensitive="No" />'
    encoding = "utf-16le" if resources else "utf-8"
    term = "\0".encode(encoding)
    xml = (header + "\0").encode("utf-16le")
    def block(data):
        return pack("<I", 2) + pack(">I", adler32(data)) + compress(data)
    def boundary(key):
        text = key.encode(encoding)
        return pack(">H", len(text) // len(term)) + text + term
    records = bytearray()
    keys = bytearray()
    for key, definition in entries:
        keys += pack(">Q", len(records)) + key.encode(encoding) + term
        records += definition if resources else definition.encode() + b"\0"
    key_block, record_block = block(keys), block(records)
    info = (pack(">Q", len(entries)) + boundary(entries[0][0]) + boundary(entries[-1][0])
            + pack(">2Q", len(key_block), len(keys)))
    info_block = block(info)
    key_header = pack(">5Q", 1, len(entries), len(info), len(info_block), len(key_block))
    path.write_bytes(pack(">I", len(xml)) + xml + pack("<I", adler32(xml)) + key_header
                     + pack(">I", adler32(key_header)) + info_block + key_block
                     + pack(">6Q", 1, len(entries), 16, len(record_block),
                            len(record_block), len(records)) + record_block)


if __name__ == "__main__":
    from base64 import b64decode
    create_dictionary(Path(__file__).with_name("sample.mdx"))
    # A transparent one-pixel GIF and a generated PCM audio byte in RIFF/WAVE format.
    pixel = b64decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7")
    write_file(Path(__file__).with_name("sample.mdd"), [
        (r"\img\pixel icon.gif", pixel), (r"\style.css", b"p { color: navy }")
    ], True)
    wav = b"RIFF" + pack("<I", 38) + b"WAVEfmt " + pack("<IHHIIHH", 16, 1, 1, 8000, 8000, 1, 8) + b"data" + pack("<I", 1) + bytes([128, 0])
    write_file(Path(__file__).with_name("sample.001.mdd"), [(r"\media\word.wav", wav)], True)
