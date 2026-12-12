// Isolate OCRTextNormalizer from Vision observations and the UI language manager.
// Only the two properties it reads are supplied by the adapter.
enum Language: String {
    case english = "en", simplifiedChinese = "zh-CN", traditionalChinese = "zh-TW"
    case japanese = "ja", classicalChinese = "lzh", korean = "ko"
    case lao = "lo", khmer = "km", thai = "th", burmese = "my"
}
class OCRSection {
    var language = Language.english
}
struct EZLanguageManager {
    static func shared() -> Self { Self() }
    func isLanguageWordsNeedSpace(_ language: Language) -> Bool { language == .english }
}
public func clean(_ text: String, _ language: String) -> String {
    let metrics = OCRSection()
    metrics.language = Language(rawValue: language) ?? .english
    return OCRTextNormalizer(metrics: metrics).normalizeText(text)
}
