"""Record the Swift OCR geometry and poetry thresholds against the production Rust module."""
import argparse
import itertools
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
OCR = HERE.parents[2] / "Easydict/Swift/Service/Apple/AppleOCREngine"


def fragment(file, start, end):
    source = (OCR / (file + ".swift")).read_text()
    first = source.index(start)
    return source[first:source.index(end, first)]


def oracle():
    # Extract the actual calculation methods. Replace the Vision image and the AppKit debug
    # console with plain input boxes and a local log sink. Keep DEBUG text out of the wire.
    return "".join([
        """import Foundation
import CoreGraphics
extension Int { var double: Double { Double(self) } }
extension Double {
    var string1f: String { String(format: "%.1f", self) }
    var string2f: String { String(format: "%.2f", self) }
}
struct EZRecognizedTextObservation { let id: Int; let boundingBox: CGRect }
struct OCRObservationPair {
    let current: EZRecognizedTextObservation
    let previous: EZRecognizedTextObservation
""",
        fragment("Model/OCRObservationPair", "    var verticalGap:", "    /// Checks if"),
        "}\nextension Array where Element == EZRecognizedTextObservation {\n",
        fragment("Model/EZRecognizedTextObservation", "    var averageHeight:", "    /// Generate"),
        "}\n",
        fragment("Model/OCRConstants", "enum OCRConstants", "    /// Root directory"),
        "}\n",
        (OCR / "Model/ConfidenceLevel.swift").read_text(),
        (OCR / "Model/PoetryStatistics.swift").read_text(),
        """struct Processor {
    struct Metrics { let averageLineHeight: Double }
    let metrics: Metrics
""",
        fragment("OCRTextProcessor", "    private func groupIntoHorizontalBands", "    /// Sorts text"),
        fragment("OCRLineAnalyzer", "    func isNewLine", "    // MARK: Private"),
        fragment("OCRPoetryDetector", "    private func applyPoetryDetectionRules", "    private func debugNonPoetry"),
        fragment("OCRPoetryDetector", "    private func debugRuleFailed", "\n}"),
        """
    func ids(_ items: [EZRecognizedTextObservation]) -> String {
        groupIntoHorizontalBands(items).map { band in
            analyzeColumnStructure(in: band, maxColumns: 2).map { column in
                column.map { String($0.id) }.joined(separator: ",")
            }.joined(separator: ";")
        }.joined(separator: "|")
    }
    func verse(_ stats: PoetryStatistics) -> Bool {
        applyPoetryDetectionRules(stats: stats)
    }
}

func bands(_ boxes: [Double]) -> String {
    guard boxes.count % 4 == 0, boxes.allSatisfy({ $0 >= 0 && $0 <= 1 }) else { return "" }
    var observations: [EZRecognizedTextObservation] = []
    for i in stride(from: 0, to: boxes.count, by: 4) {
        let box = CGRect(x: boxes[i], y: boxes[i+1], width: boxes[i+2], height: boxes[i+3])
        observations.append(.init(id: i / 4, boundingBox: box))
    }
    return Processor(metrics: .init(averageLineHeight: 0)).ids(observations)
}

func newline(_ upper: Double, _ lower: Double, _ h1: Double, _ h2: Double, _ mean: Double) -> Bool {
    let a = CGRect(x: 0, y: upper, width: 0, height: h1)
    let b = CGRect(x: 0, y: lower, width: 0, height: h2)
    let pair = OCRObservationPair(current: .init(id: 1, boundingBox: b), previous: .init(id: 0, boundingBox: a))
    return Processor(metrics: .init(averageLineHeight: mean)).isNewLine(pair: pair)
}

func poetry(_ counts: [Int]) -> Bool {
    guard counts.count == 7, counts[6] > 0 else { return false }
    let stats = PoetryStatistics(endPunctuationCount: counts[0], suffixPunctuationCount: counts[1],
        noPunctuationLineCount: counts[2], totalWordCount: counts[3], punctuationCount: counts[4],
        totalCharCount: counts[5], lineCount: counts[6])
    return Processor(metrics: .init(averageLineHeight: 0)).verse(stats)
}
""",
    ]).replace("print(", "Debug.emit(") + \
        "enum Debug { static func emit(_ message: String) {} }\n"


def rows():
    # Swift preserves input order for identical baselines, including signed zero.
    yield {"fn": "bands", "args": [[.1, -0.0, .1, .1, .2, 0.0, .1, .1]]}
    for x, width, dy in itertools.product((0.0, .2, .4, .5), (.1, .3, .5), (0, .04, .08, .15, .5)):
        boxes = [x, .80, width, .05, .62, .80, .32, .05, .61, .80-dy, .20, .05, .11, .79-dy, .22, .04]
        yield {"fn": "bands", "args": [boxes]}
        yield {"fn": "bands", "args": [[.03, .96, .91, .02] + boxes]}
    for height, mean, gap in itertools.product((.02, .04, .12), (.02, .04, .09), (-1.0, -.5, -.4, -.39, 0, .1, 1)):
        yield {"fn": "newline", "args": [.7, .7-height-gap*height, .04, height, mean]}
    for chars, words, metrics in itertools.product((19, 20, 120, 121, 180, 181, 240, 241),
                                                  (70, 71, 105, 106, 140, 141),
                                                  ((0, 0, 10, 0), (0, 1, 9, 1), (7, 7, 3, 15),
                                                   (8, 8, 2, 16), (7, 8, 2, 19), (8, 9, 1, 21))):
        end, suffix, no_punctuation, punctuation = metrics
        yield {"fn": "poetry", "args": [[end, suffix, no_punctuation, words, punctuation, chars, 10]]}


def verify(work):
    source = work / "reference"
    source.mkdir(parents=True)
    (source / "Geometry.swift").write_text(oracle())
    bridge = source / "rust/ocr-geometry"

    def run(*args):
        subprocess.run(["rust-anything", *map(str, args)], check=True)

    run("bridge", source, "Geometry.swift", "--name", "ocr-geometry", "--end-state", "scaffold")
    inputs = work / "geometry-inputs.jsonl"
    inputs.write_text("".join(json.dumps(r) + "\n" for r in rows()))
    run("record", bridge, "--inputs", inputs)
    shutil.copy(HERE / "geometry.rs", bridge / "src/port.rs")
    shutil.copy(HERE.parent / "src/ocr_geometry.rs", bridge / "src/ocr_geometry.rs")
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
        with tempfile.TemporaryDirectory(prefix="easydict-geometry-") as work:
            verify(Path(work))
