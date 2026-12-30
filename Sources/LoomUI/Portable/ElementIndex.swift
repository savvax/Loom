import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

public struct LoomElementIndex {
    public typealias Row = [String: Any]
    let rows: [Row]
    let frames: [CGRect]
    let parents: [Int]
    let children: [Int: [Int]]

    public init(_ rows: [Row]) {
        self.rows = rows
        frames = rows.map { row in
            guard let f = LoomElementDiff.numbers(row["frame"]), f.count == 4 else { return .zero }
            return CGRect(x: f[0].doubleValue, y: f[1].doubleValue, width: f[2].doubleValue, height: f[3].doubleValue)
        }
        var stack = [Int](), parents = [Int]()
        for (i, row) in rows.enumerated() {
            let depth = max(0, row["depth"] as? Int ?? 0)
            while stack.count > depth { stack.removeLast() }
            parents.append(stack.last ?? -1)
            stack.append(i)
        }
        self.parents = parents
        children = Dictionary(grouping: rows.indices, by: { parents[$0] })
    }

    func ancestors(_ i: Int) -> DropFirstSequence<UnfoldFirstSequence<Int>> {
        sequence(first: i) { parents[$0] >= 0 ? parents[$0] : nil }.dropFirst()
    }

    func overlaps(_ i: Int, _ j: Int) -> Bool {
        guard i != j, rows[i]["visible"] as? Bool == true, rows[j]["visible"] as? Bool == true else { return false }
        let intersection = frames[i].intersection(frames[j])
        return intersection.width > 0 && intersection.height > 0
    }

    func matchesName(_ i: Int, _ value: String) -> Bool {
        let row = rows[i]
        return row["id"] as? String == value || row["path"] as? String == value || row["kind"] as? String == value ||
            (row["components"] as? [String] ?? []).contains { $0.hasPrefix(value + "@") || $0 == value }
    }

    struct Invalid: Error, CustomStringConvertible { let description: String }

    private func predicate(_ reader: inout LoomRustReader) -> ((Int) -> Bool)? {
        guard let kind = reader.text() else { return nil }
        if kind == "frame" {
            let operators: [(Double, Double) -> Bool] = [(!=), (<=), (>=), (==), (==), (<), (>)]
            guard let axis = reader.byte(), axis < 4, let op = reader.byte(), Int(op) < operators.count, let target = reader.double() else { return nil }
            return { [compare = operators[Int(op)]] i in
                let frame = frames[i]
                return compare(axis == 0 ? frame.minX : axis == 1 ? frame.minY : axis == 2 ? frame.width : frame.height, target)
            }
        }
        guard let field = reader.text(), let op = reader.text(), let target = reader.text() else { return nil }
        let invert = op == "!="
        return { i in
            let row = rows[i]
            switch kind {
            case "ancestor": return ancestors(i).contains { matchesName($0, target) } != invert
            case "parent": return (parents[i] >= 0 && matchesName(parents[i], target)) != invert
            case "component": return ((row["components"] as? [String] ?? []).contains { $0.hasPrefix(target + "@") || $0 == target }) != invert
            case "overlaps": return (children[parents[i]] ?? []).contains { j in
                (target == "true" || matchesName(j, target)) && overlaps(i, j)
            } != invert
            default: break
            }
            var value: Any? = row[field]
            if field == "truncated" { value = (row["measurement"] as? Row)?["truncated"] }
            if field == "clipped" { value = row["clippedBy"] != nil }
            if kind == "style" { value = (row["style"] as? Row)?[field] }
            if kind == "flag" { value = (value as? Bool == true) ? "true" : "false" }
            let actual = value.map { String(describing: $0) } ?? ""
            if op == "~" { return actual.localizedCaseInsensitiveContains(target) }
            if kind == "style" && target.hasPrefix("#") {
                return (LoomElementDiff.channels(actual) == LoomElementDiff.channels(target) && LoomElementDiff.channels(target) != nil) != invert
            }
            return (actual == target) != invert
        }
    }

    public func query(_ selector: String, tokens: Int = 2000) throws -> Row {
        var reply = LoomRustReader(try loom_inspection_selector(selector, selector.utf8.count).bytes())
        if let error = reply.text(), !error.isEmpty { throw Invalid(description: error) }
        guard let filters = reply.items(minimum: 12, predicate), reply.isAtEnd else { throw Invalid(description: "Invalid selector") }
        var budget = min(64000, max(256, tokens)) * 3 - 80
        var matches = [Row](), count = 0
        for i in rows.indices where filters.allSatisfy({ $0(i) }) {
            count += 1
            guard budget > 0 else { continue }
            let entry = rows[i].filter { ["id", "kind", "role", "path", "frame", "text", "source", "components", "skin", "clippedBy", "measurement"].contains($0.key) }
            budget -= try JSONSerialization.data(withJSONObject: entry).count + 1
            if budget >= 0 { matches.append(entry) }
        }
        return ["count": count, "matches": matches, "more": count > matches.count || rows.last?["more"] as? Bool == true]
    }
}
