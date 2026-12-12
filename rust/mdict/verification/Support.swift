import Foundation

// MARK: - AppPathManager

// Isolate the original reader's metadata cache in the verification directory.
struct AppPathManager {
    static let current = Self()

    let mdictMetadataCacheDirectory = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().appendingPathComponent("metadata")
}

func logError(_ message: String) {
    FileHandle.standardError.write(Data((message + "\n").utf8))
}
