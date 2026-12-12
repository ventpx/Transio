import Foundation

// JSON arrays use signed integers. Values outside the byte domain are inapplicable.
func digestBytes(_ values: [Int]) -> [Int]? {
    var bytes = [UInt8]()
    for value in values {
        guard let byte = UInt8(exactly: value) else { return nil }
        bytes.append(byte)
    }
    return ripemd128(Data(bytes)).map(Int.init)
}

func inflectedForms(_ word: String) -> [String] {
    MDictInflection.candidates(for: word)
}

// Exercise the public file lookup, including the distinction between a missing
// entry and a file the reader cannot open.
func lookupSample(_ word: String, _ path: String) -> [String] {
    guard path.hasSuffix(".mdx") else { return ["unsupported file"] }
    do {
        let url = fixtureURL(path)
        let stem = url.deletingPathExtension()
        let companions = [stem.appendingPathExtension("001.mdd"), stem.appendingPathExtension("mdd")]
        let dictionary = try MDictDictionary(mdxURL: url, mddURLs: companions.filter {
            FileManager.default.fileExists(atPath: $0.path)
        })
        guard let text = try dictionary.lookup(word) else { return ["missing"] }
        return ["entry", text]
    } catch {
        return ["unreadable"]
    }
}

func lookupResourceSample(_ key: String, _ path: String) -> [Int]? {
    guard path.hasSuffix(".mdx") else { return nil }
    let url = fixtureURL(path)
    let stem = url.deletingPathExtension()
    let companions = [stem.appendingPathExtension("001.mdd"), stem.appendingPathExtension("mdd")]
    guard let dictionary = try? MDictDictionary(mdxURL: url, mddURLs: companions),
          let bytes = try? dictionary.lookupResource(key)
    else { return nil }
    return bytes.map(Int.init)
}

// Record portable fixture names even though the driver changes directories.
// Absolute paths from the generated media and encrypted samples take precedence.
private func fixtureURL(_ path: String) -> URL {
    let directory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    return URL(fileURLWithPath: path, relativeTo: directory).absoluteURL
}
