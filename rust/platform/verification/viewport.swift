// Temporary wire adapter to the original AppKit query window's static geometry method.
public func viewport(_ content: Double, _ available: Double, _ screen: Double, _ maximum: Double, _ raw: Int) -> [Double] {
    guard let stage = QueryWindowStreamingStage(rawValue: raw) else { return [] }
    let next = QueryWindowStreamingGrowth.calculate(contentHeight: content, availableHeight: available,
        visibleScreenHeight: screen, maximumWindowHeight: maximum, stage: stage)
    return [next.viewportHeight, Double(next.stage.rawValue)]
}
