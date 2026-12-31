import CLoomBridge
import LoomGeometry

package struct LoomLayerTrack {
    package static let contentsDuration = 0.2

    package let name, path: String
    package let duration, delay, offset: Double, since: Double?
    package let isAdditive, fillsBefore, fillsAfter, stays, repeats, isDiscrete: Bool
    package let whole: LoomTiming?, times: [Double], curves: [LoomTiming]
    package let values: [LoomAnimatedValue]

    package static func read(_ record: Value, colors: Int? = nil, isShape: Bool = false, isGradient: Bool = false, mixesColor: Bool = false,
                             isContents: Bool = false, pictures: Int = 0) -> (shown: Int, tracks: [LoomLayerTrack]) {
        let surface = LoomLayerSurface(colors: colors ?? 0, pictures: pictures, is_shape: isShape, is_gradient: isGradient, is_contents: isContents, mixes_color: mixesColor)
        let input = LoomRustPacket.compactRecord(record)
        var buffer = [UInt8](repeating: 0, count: 4096)
        let answer = loom_layer_tracks(input, input.count, surface, &buffer, buffer.count)
        guard answer.state == LOOM_BRIDGE_DONE, let bytes = answer.id == 0 ? buffer : try? answer.bytes() else { return (0, []) }
        var reader = LoomRustReader(bytes, count: answer.length)
        guard let shown = reader.count(), let tracks = reader.items({ LoomLayerTrack(&$0) }) else { return (0, []) }
        return (shown, tracks)
    }

    private init?(_ reader: inout LoomRustReader) {
        func flag() -> Bool { reader.byte() == 1 }
        func numbers() -> [Double]? { reader.items(minimum: 8) { $0.double() } }
        func curve(_ reader: inout LoomRustReader) -> LoomTiming? {
            guard let a = reader.double(), let b = reader.double(), let c = reader.double(), let d = reader.double() else { return nil }
            return .bezier(a, b, c, d)
        }
        guard let name = reader.utf8(), let path = reader.utf8(), let duration = reader.double(), let delay = reader.double(), let offset = reader.double() else { return nil }
        (self.name, self.path, self.duration, self.delay, self.offset) = (name, path, duration, delay, offset)
        (isAdditive, fillsBefore, fillsAfter, stays, repeats, isDiscrete) = (flag(), flag(), flag(), flag(), flag(), flag())
        let hasMoment = flag(), isWhole = flag()
        since = hasMoment ? reader.double() : nil
        whole = isWhole ? curve(&reader) : nil
        guard let times = numbers(), let curves = reader.items(minimum: 32, curve), let width = reader.count(), let numbers = numbers() else { return nil }
        (self.times, self.curves) = (times, curves)
        values = stride(from: 0, to: numbers.count, by: max(1, width)).map { Self.value(numbers, at: $0, width: width, path: path) }
    }

    package var isColor: Bool { path == "backgroundColor" || path == "fillColor" }

    package func key(_ key: String) -> String { name.isEmpty ? key : key + "." + name }

    private static func value(_ n: [Double], at i: Int, width: Int, path: String) -> LoomAnimatedValue {
        switch path {
        case "position", "endPoint": return .point(CGPoint(x: n[i], y: n[i + 1]))
        case "bounds": return .size(CGSize(width: n[i], height: n[i + 1]))
        case "transform":
            return .transform(LoomTransform3D(m11: n[i], m12: n[i + 1], m13: n[i + 2], m14: n[i + 3], m21: n[i + 4], m22: n[i + 5], m23: n[i + 6], m24: n[i + 7],
                                              m31: n[i + 8], m32: n[i + 9], m33: n[i + 10], m34: n[i + 11], m41: n[i + 12], m42: n[i + 13], m43: n[i + 14], m44: n[i + 15]))
        case "locations": return .numbers(Array(n[i ..< i + width]))
        default: return .number(n[i])
        }
    }
}
