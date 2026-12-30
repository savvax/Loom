import Foundation
import LoomCore

extension TextSystem: LoomRustMeasurer {
    package func pageMeasurement(_ kind: UInt32, _ request: LoomRustReader) -> [UInt8]? { measurement(kind, request) }

    func measurement(_ kind: UInt32, _ request: LoomRustReader, keeping kept: LoomRustSpans? = nil) -> [UInt8]? {
        var request = request
        switch kind {
        case 0:
            guard let width = request.double(), request.integer(8) != nil else { return nil }
            var fallback = request, style = Style()
            guard let leaf = request.readLeaf(into: &style, keeping: kept) else { return nil }
            let maxWidth: CGFloat = width.isFinite ? CGFloat(width) : .greatestFiniteMagnitude
            let size: CGSize, broke: Bool?, baseline: CGFloat?
            if !style.hasCounter {
                let box = self.box(style, font: leaf.font, foreground: leaf.foreground, maxWidth: maxWidth)
                (size, broke, baseline) = (box.size, textBrokeLines(box), box.origins.first?.y)
            } else {
                guard let rows = fallback.rows(), let made = Element.detached(rows, vectors: [], contentOnly: true) else { return nil }
                (size, broke, baseline) = withExtendedLifetime(made.ancestors) { (measureText(made.element, maxWidth: maxWidth), textBrokeLines(made.element), firstBaseline(made.element)) }
            }
            var out = LoomRustPacket.size(size)
            out[5] = 3
            out.append(broke == true ? 2 : broke == false ? 1 : 0)
            guard let baseline, (0...1e7).contains(baseline), !width.isFinite || broke == false && size.width < maxWidth else { return out }
            out[5] = 4
            out.append(4)
            for shift in stride(from: 0, to: 64, by: 8) { out.append(UInt8(truncatingIfNeeded: Double(baseline).bitPattern &>> shift)) }
            return out
        case 1: var style = Style(); return request.readLeaf(into: &style).map { LoomRustPacket.size(self.imageSize(style, font: $0.font)) }
        case 10:
            guard let height = request.double(), let leaf = request.hostedLeaf() else { return nil }
            if leaf.kind != .textField { _ = measureText(leaf, maxWidth: .greatestFiniteMagnitude) }
            return (leaf.kind == .textField ? fieldBaseline(leaf, height: height) : firstBaseline(leaf)).map { LoomRustPacket.size(CGSize(width: 0, height: $0)) }
        case 25:
            var style = Style()
            guard let area = request.rect(), let bytes = request.counts(), bytes.count.isMultiple(of: 2),
                  let leaf = request.readLeaf(into: &style) else { return nil }
            let box = box(style, font: leaf.font, foreground: leaf.foreground, maxWidth: area.width)
            guard LoomGlyphAtlas.supports(box) else { return nil }
            let text = box.string as String
            let ends = bytes.compactMap { text.utf8.index(text.startIndex, offsetBy: $0, limitedBy: text.endIndex)?.utf16Offset(in: text) }
            guard ends.count == bytes.count else { return nil }
            let ranges = stride(from: 0, to: ends.count, by: 2).map { NSRange(location: ends[$0], length: max(0, ends[$0 + 1] - ends[$0])) }
            let origin = TextLayer.origin(box, bounds: CGRect(origin: .zero, size: area.size), inset: Insets(), align: style.textAlign)
            var line = 0
            return LoomRustPacket(.list(zip(ranges, box.embeddedRects(ranges)).map { range, rect in
                while line < box.lines.count && NSMaxRange(box.lines[line].characterRange) <= range.location { line += 1 }
                guard let rect, line < box.lines.count else { return .null }
                return .list([.int(line), .double(origin.x + rect.minX), .double(origin.y + rect.minY), .double(rect.width), .double(rect.height)])
            })).bytes
        default: return nil
        }
    }
}
