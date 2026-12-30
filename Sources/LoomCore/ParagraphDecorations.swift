import Foundation
import LoomGeometry

struct LoomParagraphDecorations {
    typealias Shape = LoomParagraphShape

    private var embedded: [Shape.EmbeddedItem] = []
    private(set) var items: [Shape.Decoration] = []

    mutating func append(_ line: Shape.Line, at index: Int, start: Int, isTruncated: Bool,
                         paragraph: LoomParagraph, font: LoomFont) {
        if isTruncated, Self.takesColorFromContext(line.line, before: start) { return }
        paragraph.label.forEachDecorationRun(in: line.range) { range, run in
            let isEmbedded = appendEmbeddedItems(paragraph.embeddedRanges, in: range, line: line.line, at: index)
            let isDecorated = line.isLastAllowedLine || !Self.contains(range.location, in: paragraph.undecoratedRanges)
            guard isDecorated else { return }
            if !isEmbedded, run.strikethrough {
                let capHeight = LoomTextBaseline.capHeight(run.font ?? font)
                appendRule(.strikethrough, range: range, height: capHeight, color: run.color, line: line, at: index)
            }
            if run.underline || Self.contains(range.location, in: paragraph.underlineRanges) {
                appendRule(.underline, range: range, height: line.frame.height, color: run.color, line: line, at: index)
            }
        }
    }

    func placedEmbeddedItems(in shape: Shape) -> [Shape.EmbeddedItem] {
        embedded.map { item in
            let line = shape.lines[item.line]
            let pen = floor(line.line.pen(flush: line.flush, width: shape.size.width))
            let rect = item.rect.offsetBy(dx: line.frame.minX, dy: line.frame.minY).offsetBy(dx: pen, dy: 0)
            return .init(index: item.index, line: item.line, range: item.range, rect: Self.floored(rect, to: shape.options.embeddedPixelScale))
        }
    }

    private mutating func appendRule(_ kind: Shape.Decoration.Kind, range: NSRange, height: CGFloat,
                                     color: LoomColor?, line: Shape.Line, at index: Int) {
        let lower = floor(line.line.caret(at: range.location).primary)
        var upper = ceil(line.line.caret(at: NSMaxRange(range)).primary)
        if line.isLastAllowedLine {
            if lower > 0, upper == 0, !Self.runsLeft(range, from: lower, in: line.line) { upper = line.frame.width }
            let visibleIndex = line.line.character(at: CGPoint(x: lower, y: line.frame.minY))
            if lower == 0, !NSLocationInRange(visibleIndex, range) { return }
        }
        let frame = CGRect(x: lower < upper ? lower : upper, y: 0, width: abs(upper - lower), height: height)
        items.append(.init(kind: kind, line: index, range: range, color: color, frame: frame))
    }

    private mutating func appendEmbeddedItems(_ ranges: [NSRange], in range: NSRange, line: LoomShapedLine, at lineIndex: Int) -> Bool {
        var index = ranges.prefixEnd { NSMaxRange($0) <= range.location }
        var found = false
        while index < ranges.count, ranges[index].location < NSMaxRange(range) {
            let part = NSIntersectionRange(ranges[index], range)
            if let rect = Self.embeddedRect(for: part, in: line) {
                embedded.append(.init(index: index, line: lineIndex, range: part, rect: rect))
            }
            found = true
            index += 1
        }
        return found
    }

    private static func embeddedRect(for range: NSRange, in line: LoomShapedLine) -> CGRect? {
        let lineRange = line.characterRange
        let start = line.caret(at: range.location)
        guard range.location >= lineRange.location, NSMaxRange(range) <= NSMaxRange(lineRange),
              lineRange.location == range.location || start.primary != 0 else { return nil }

        let extent = line.glyphExtent(of: range)
        let left = floor(extent.map { Double($0.minX) } ?? start.secondary)
        let right = ceil(extent.map { Double($0.maxX) } ?? line.caret(at: NSMaxRange(range)).secondary)
        guard abs(right - left) < 200 else { return nil }
        var width = floor(abs(right - left))
        if Int(width) % 2 != 0 { width += 1 }
        let metrics = line.metrics
        let height = metrics.ascent + metrics.descent
        let rect = CGRect(x: min(left, right) + 1, y: floor(metrics.descent - height), width: width, height: ceil(height))
        return rect.insetBy(dx: -2, dy: -2)
    }

    private static func runsLeft(_ range: NSRange, from start: CGFloat, in line: LoomShapedLine) -> Bool {
        line.glyphExtent(of: range).map { $0.minX + $0.maxX < start * 2 } ?? false
    }

    private static func takesColorFromContext(_ line: LoomShapedLine, before start: Int) -> Bool {
        line.contextColorStart.map { $0 <= start } ?? false
    }

    private static func floored(_ rect: CGRect, to scale: CGFloat?) -> CGRect {
        guard let scale else { return rect }
        return CGRect(x: floor(rect.minX * scale) / scale, y: floor(rect.minY * scale) / scale,
                      width: floor(rect.width * scale) / scale, height: floor(rect.height * scale) / scale)
    }

    private static func contains(_ location: Int, in ranges: [NSRange]) -> Bool {
        let index = ranges.prefixEnd { NSMaxRange($0) <= location }
        return index < ranges.count && NSLocationInRange(location, ranges[index])
    }
}
