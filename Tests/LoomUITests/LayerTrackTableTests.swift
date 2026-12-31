import AppKit
import LoomCore
import LoomCoreAnimationCA
import XCTest

final class LayerTrackTableTests: XCTestCase {
    func testALayerGetsTheTracksOfTheTable() throws {
        let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Fixtures/layer-tracks.json")
        let table = try XCTUnwrap(LoomJSON.decodeUTF8(Data(contentsOf: file), maxBytes: 1 << 20, maxNodes: 65_536)?.asList)
        XCTAssertGreaterThan(table.count, 90)
        for case let .record(row) in table {
            let found = try tracks(row), wanted = try XCTUnwrap(row["result"])
            XCTAssertTrue(same(found, wanted), "\(row["name"]?.asString ?? ""): \(found)")
        }
    }

    private func same(_ a: Value, _ b: Value) -> Bool {
        if let a = a.asDouble, let b = b.asDouble { return a == b || a.isNaN && b.isNaN || abs(a - b) < 1e-6 }
        if let a = a.asList, let b = b.asList { return a.count == b.count && zip(a, b).allSatisfy(same) }
        guard case let .record(a) = a, case let .record(b) = b else { return a == b }
        return a.count == b.count && a.allSatisfy { name, value in b[name].map { same(value, $0) } == true }
    }

    private func tracks(_ row: LoomRecord) throws -> Value {
        let record = row["record"] ?? .null, layer: CALayer
        switch row["on"]?.asString {
        case "gradient":
            let gradient = CAGradientLayer()
            gradient.colors = row["stops"]?.asInt.map { Array(repeating: CGColor(gray: 1, alpha: 1), count: $0) }
            layer = gradient
        case "shape": layer = CAShapeLayer()
        default: layer = CALayer()
        }
        let pictures = try (0..<(row["pictures"]?.asInt ?? 0)).map { _ in
            try XCTUnwrap(CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)?.makeImage())
        }
        let now = CACurrentMediaTime()
        var result: [String: Value] = [:]
        switch (row["call"]?.asString, record) {
        case ("transition", let .record(spec)): LoomHostedKeyframes.transition(spec, on: layer, key: "k")
        case ("sequence", let .record(spec)):
            LoomHostedKeyframes.sequence(spec, frames: pictures, on: layer, key: "k")
            result["shown"] = pictures.firstIndex { $0 === layer.contents as AnyObject? }.map { .int($0) }
        default:
            let color: ((Double) -> CGColor)? = row["colored"]?.isTruthy == true ? { CGColor(gray: $0, alpha: 1) } : nil
            let runs = LoomHostedKeyframes.run(record, on: layer, key: "k", color: color)
            XCTAssertEqual(runs, layer.animationKeys() != nil)
        }
        let keys = layer.animationKeys() ?? []
        result["tracks"] = .list(try keys.map { key in try .record(LoomRecord(track(XCTUnwrap(layer.animation(forKey: key)), key, pictures, now))) })
        if let gradient = layer as? CAGradientLayer {
            if keys.contains(where: { $0.hasSuffix("endPoint") || keys.count == 1 && path(layer, $0) == "endPoint" }) { result["end"] = [.double(gradient.endPoint.x), .double(gradient.endPoint.y)] }
            result["stops"] = gradient.locations.map { .list($0.map { .double($0.doubleValue) }) }
        }
        return .record(LoomRecord(result))
    }

    private func path(_ layer: CALayer, _ key: String) -> String? { (layer.animation(forKey: key) as? CAKeyframeAnimation)?.keyPath }

    private func track(_ animation: CAAnimation, _ key: String, _ pictures: [CGImage], _ now: Double) throws -> [String: Value] {
        var row: [String: Value] = ["key": .string(key), "duration": .double(animation.duration), "curve": animation.timingFunction.map(points)]
            .compactMapValues { $0 }
        if animation.beginTime != 0 {
            let fromNow = abs(animation.beginTime - now) < 3
            row[fromNow ? "delay" : "begin"] = .double(fromNow ? ((animation.beginTime - now + 0.001) * 10).rounded(.down) / 10 : animation.beginTime)
        }
        if animation.fillMode == .backwards || animation.fillMode == .both { row["before"] = true }
        if animation.fillMode == .forwards || animation.fillMode == .both { row["after"] = true }
        if !animation.isRemovedOnCompletion { row["stays"] = true }
        if animation.repeatCount == .infinity { row["repeats"] = true }
        if animation.timeOffset != 0 { row["offset"] = .double(animation.timeOffset) }
        guard let frames = animation as? CAKeyframeAnimation, let path = frames.keyPath, let values = frames.values else {
            row["path"] = "transition"
            return row
        }
        row["path"] = .string(path)
        if frames.isAdditive { row["additive"] = true }
        if frames.calculationMode == .discrete { row["discrete"] = true }
        row["times"] = frames.keyTimes.map { .list($0.map { .double($0.doubleValue) }) }
        if let curves = frames.timingFunctions {
            XCTAssertEqual(curves.count, max(1, values.count - 1))
            let all = curves.map(points)
            row["curves"] = .list(Set(all).count == 1 ? [all[0]] : all)
        }
        row["values"] = .list(values.map { value in
            let number = value as? NSValue
            switch path {
            case "contents": return .int(pictures.firstIndex { $0 === value as AnyObject } ?? -1)
            case "position", "endPoint": return list([number?.pointValue.x, number?.pointValue.y])
            case "bounds": return list([number?.rectValue.width, number?.rectValue.height])
            case "locations": return list((value as? [NSNumber] ?? []).map { CGFloat($0.doubleValue) })
            case "backgroundColor", "fillColor": return .double((value as! CGColor).components?.first ?? -1)
            case "transform":
                let t = number?.caTransform3DValue ?? CATransform3DIdentity
                return list([t.m11, t.m12, t.m13, t.m14, t.m21, t.m22, t.m23, t.m24, t.m31, t.m32, t.m33, t.m34, t.m41, t.m42, t.m43, t.m44])
            default: return .double((value as? NSNumber)?.doubleValue ?? -1)
            }
        })
        return row
    }

    private func list(_ numbers: [CGFloat?]) -> Value { .list(numbers.map { .double(Double($0 ?? -1)) }) }

    private func points(_ curve: CAMediaTimingFunction) -> Value {
        var points = [Float](repeating: 0, count: 4)
        curve.getControlPoint(at: 1, values: &points)
        curve.getControlPoint(at: 2, values: &points[2])
        return .list(points.map { .double(Double($0)) })
    }
}
