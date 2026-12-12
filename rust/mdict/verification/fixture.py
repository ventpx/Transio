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


def create_media_dictionary(directory):
    """Build a test dictionary from distributable resources for the GUI and Swift replay."""
    from shutil import copyfile
    rows = [
        ("anchor", '<a href="entry://two%20words#noun">two words</a>'),
        ("audio", "<a href='sound://media/word.wav'>audio</a>"),
        ("constructor", """<a href="javascript:new Audio('media/word.wav').play()">🔈</a>"""),
        ("external", '<img src="https://example.invalid/photo.jpg"><audio src="file:///path">'),
        ("image", '<img src="img/pixel%20icon.gif#first">'),
        ("inline", '<b style="background:url(img/pixel%20icon.gif)">example</b>'),
        ("missing", "<a href='sound://missing.wav'>missing</a>"),
        ("multimedia", """<link rel="stylesheet" href="style.css">
            <h2>dictionary</h2><p><i>noun</i> · /ˈdɪkʃənəri/ <a href="sound://media/word.wav">UK</a></p>
            <p>词典，辞书</p><p>See <a href="entry://anchor">anchor</a></p>"""),
        ("numbered", '<audio src="media/word.wav" controls></audio>'),
        ("quoted", '<a href="javascript:new Audio(&quot;media/word.wav&quot;)">play</a>'),
        ("resourcebudget", '<img src="img/pixel%20icon.gif">' * 98),
        ("srcset", '<img srcset="img/pixel%20icon.gif 1x, alternate.png 2x">'),
        ("style", '<LINK HREF="style.css?v=1" rel="stylesheet"><p>styled</p>'),
        ("upper", '<a href="MDICT-sound://media/word.wav?region=UK">UK</a>'),
    ]
    path = directory / "media.mdx"
    write_file(path, sorted(rows), False)
    for suffix in (".mdd", ".001.mdd"):
        copyfile(Path(__file__).with_name("sample" + suffix), path.with_suffix(suffix))
    path.with_suffix(".css").write_text("h2 { color: #1672c6 }", encoding="utf-8")
    return path, [word for word, _ in rows]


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
