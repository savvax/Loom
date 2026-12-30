import Foundation
import LoomGeometry

package struct LoomNativeMotion: StylePart {
    static let defaults = LoomNativeMotion()
    package static let appearKey = "loom.appear", appearOpacityKey = "loom.appearOpacity"
    package static let retireKey = "loom.retire", retireScaleKey = "loom.retireScale", retireSlideKey = "loom.retireSlide"
    package static let exitKeys = [retireKey, retireScaleKey, retireSlideKey]
    static let property = UInt64(0x3fff)

    package struct Side: Hashable {
        package fileprivate(set) var slide: LoomCurve?, scale: LoomCurve?, fade: LoomCurve?
        package fileprivate(set) var factor = 0.0, duration = 0.0, growsFromPivot = false
        fileprivate var x = 0.0, y = 0.0, ownSizes = false

        package func offset(in size: CGSize, flipped: Bool) -> CGPoint {
            CGPoint(x: ownSizes ? x * size.width : x, y: (ownSizes ? y * size.height : y) * (flipped ? 1 : -1))
        }
    }

    package fileprivate(set) var enter: Side?, exit: Side?, move: LoomCurve?
    fileprivate var plainGlide: LoomCurve?
    package var glide: LoomCurve? { plainGlide ?? move }

    package static func scaledTransform(_ factor: CGFloat, size: CGSize, anchor: CGPoint, pivot: CGPoint? = nil) -> LoomTransform3D {
        let pivot = pivot ?? CGPoint(x: size.width * 0.5, y: size.height * 0.5)
        let x = pivot.x - size.width * anchor.x, y = pivot.y - size.height * anchor.y
        return LoomTransform3D.identity.translatedBy(x: x, y: y, z: 0).scaledBy(x: factor, y: factor, z: 1).translatedBy(x: -x, y: -y, z: 0)
    }
}

extension LoomCurve {
    package func bounded(_ longest: Double) -> LoomCurve { LoomCurve(kind: kind, duration: min(longest, duration), delay: min(longest, delay)) }
}

extension LoomRustReader {
    mutating func hostedMotion() -> LoomNativeMotion? {
        fields(LoomNativeMotion()) { motion, name, reader in
            switch name {
            case "enter": return reader.side(&motion.enter)
            case "exit": return reader.side(&motion.exit)
            case "move": return reader.curve(&motion.move)
            case "glide": return reader.curve(&motion.plainGlide)
            default: return false
            }
        }
    }

    private mutating func side(_ result: inout LoomNativeMotion.Side?) -> Bool {
        result = fields(LoomNativeMotion.Side()) { side, name, reader in
            switch name {
            case "slide": return reader.curve(&side.slide)
            case "scale": return reader.curve(&side.scale)
            case "fade": return reader.curve(&side.fade)
            case "x": return reader.number(&side.x)
            case "y": return reader.number(&side.y)
            case "factor": return reader.number(&side.factor)
            case "duration": return reader.number(&side.duration)
            case "ownSizes": return reader.flag(&side.ownSizes)
            case "growsFromPivot": return reader.flag(&side.growsFromPivot)
            default: return false
            }
        }
        return result != nil
    }

    private mutating func curve(_ result: inout LoomCurve?) -> Bool {
        guard let curve = fields((timing: "", points: [Double](), duration: 0.0, delay: 0.0), { curve, name, reader in
            switch name {
            case "timing":
                curve.timing = reader.byte() == 5 ? reader.utf8() ?? "" : ""
                return !curve.timing.isEmpty
            case "points":
                curve.points = (reader.value()?.asList ?? []).compactMap(\.asDouble)
                return curve.points.count == 4
            case "duration": return reader.number(&curve.duration)
            case "delay": return reader.number(&curve.delay)
            default: return false
            }
        }) else { return false }
        let p = curve.points
        let kind: LoomCurve.Kind
        switch (curve.timing, p.count) {
        case ("spring", 4): kind = .spring(mass: p[0], stiffness: p[1], damping: p[2], springDuration: p[3])
        case ("bezier", 4): kind = .bezier(p[0], p[1], p[2], p[3])
        case (let name, 0) where LoomTiming.names.dropFirst().contains(name): kind = .timing(name)
        default: return false
        }
        result = LoomCurve(kind: kind, duration: curve.duration, delay: curve.delay)
        return true
    }

    private mutating func number(_ result: inout Double) -> Bool {
        guard byte() == 4, let number = double() else { return false }
        result = number
        return true
    }

    private mutating func flag(_ result: inout Bool) -> Bool {
        result = byte() == 2
        return result
    }

    private mutating func fields<T>(_ start: T, _ read: (inout T, String, inout LoomRustReader) -> Bool) -> T? {
        guard byte() == 7, let count = count() else { return nil }
        var result = start
        for _ in 0 ..< count { guard let name = utf8(), read(&result, name, &self) else { return nil } }
        return result
    }
}
