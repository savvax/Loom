import CLoomBridge
import Foundation
import LoomBridge

private extension LoomWallpaperRGB {
    init(_ c: [Float]) {
        self.init(red: c.first ?? 0, green: c.count > 1 ? c[1] : 0, blue: c.count > 2 ? c[2] : 0)
    }
}

public enum LoomWallpaperGradient {
    public static func positions(_ phase: Int) -> [CGPoint] {
        var points = [LoomVectorPoint](repeating: .init(), count: 4)
        loom_wallpaper_phase(Int64(phase), &points, points.count)
        return points.map { CGPoint(x: $0.x, y: $0.y) }
    }

    public static func pixels(width: Int, height: Int, rowBytes: Int, colors: [[Float]], positions: [CGPoint], flipVertical: Bool = false) -> [UInt8] {
        let (count, tooLarge) = rowBytes.multipliedReportingOverflow(by: height)
        guard width > 0, height > 0, rowBytes > 0, !tooLarge else { return [] }
        var bytes = [UInt8](repeating: 0, count: count)
        let stops = colors.map(LoomWallpaperRGB.init), points = positions.map { LoomVectorPoint(x: $0.x, y: $0.y) }
        loom_wallpaper_pixels(width, height, rowBytes, false, flipVertical, stops, points, min(stops.count, points.count), &bytes, count)
        return bytes
    }
}

public enum LoomWallpaperLayout {
    public static func points(size: CGSize, rotation: CGFloat) -> (CGPoint, CGPoint) {
        let line = loom_wallpaper_ends(size.width, size.height, rotation)
        return (CGPoint(x: line.x, y: line.y), CGPoint(x: line.width, y: line.height))
    }

    public static func canvas(_ value: Value?, screen: CGSize) -> CGSize? {
        if case .string("screen")? = value { return screen }
        guard case let .list(sides)? = value, sides.count == 2 else { return nil }
        let size = loom_wallpaper_canvas(sides[0].asDouble ?? 0, sides[1].asDouble ?? 0)
        return size.x > 0 ? CGSize(width: size.x, height: size.y) : nil
    }

    public static func tileFrames(in frame: CGRect, image: CGSize, tiled: Bool, fromBottom: Bool) -> [CGRect] {
        let rect = LoomControlRect(x: frame.minX, y: frame.minY, width: frame.width, height: frame.height)
        var tiles = [LoomControlRect](repeating: .init(), count: tiled ? 256 : 1)
        let n = loom_wallpaper_tiles(rect, image.width, image.height, tiled, fromBottom, &tiles, tiles.count)
        return tiles.prefix(n).map { CGRect(x: $0.x, y: $0.y, width: $0.width, height: $0.height) }
    }
}

public final class LoomWallpaperMotion {
    public struct PictureKey: Hashable {
        public let width, height: Int
        public let colors: [[UInt32]]
        public let positions: [UInt64]

        public init(_ size: CGSize, _ colors: [[Float]], _ positions: [CGPoint]) {
            (width, height, self.colors) = (Int(size.width), Int(size.height), colors.map { $0.map(\.bitPattern) })
            self.positions = positions.flatMap { [Double($0.x).bitPattern, Double($0.y).bitPattern] }
        }
    }

    public struct Picture {
        public let bgra: [UInt8]
        public let width: Int
        public let height: Int

        public func frame(over area: CGRect) -> CGRect {
            area.insetBy(dx: -area.width / CGFloat(width - 2), dy: -area.height / CGFloat(height - 2))
        }
    }

    public var turn = 0
    private let motion = try? LoomBridgeObject(loom_wallpaper_motion())
    private var bytes = [UInt8](repeating: 0, count: 18 * 18 * 4)
    private var shown: Picture?
    private var settled: (phase: Int, frame: CGSize, colors: [[Float]])?

    public init() {}

    public func picture(colors: [[Float]], phase: Int, duration: Double, in frame: CGSize, at time: Double, reducesMotion: Bool = false) -> (picture: Picture, moving: Bool)? {
        var empty: [PictureKey: Picture] = [:]
        return picture(colors: colors, phase: phase, duration: duration, in: frame, at: time, reducesMotion: reducesMotion, cache: &empty, cachesStill: false)
    }

    public func picture(colors: [[Float]], phase: Int, duration: Double, in frame: CGSize, at time: Double, reducesMotion: Bool = false, cache: inout [PictureKey: Picture], cachesStill: Bool = true) -> (picture: Picture, moving: Bool)? {
        if let settled, settled.phase == phase, settled.frame == frame, settled.colors == colors, let shown { return (shown, false) }
        let stops = colors.map(LoomWallpaperRGB.init)
        let next = loom_wallpaper_picture(motion?.id ?? 0, stops, stops.count, Int64(phase), duration, frame.width, frame.height, time, reducesMotion, &bytes, bytes.count)
        guard next.width > 0 else { return nil }
        settled = next.moving ? nil : (phase, frame, colors)
        if !next.changed, let shown { return (shown, next.moving) }
        let picture = Picture(bgra: Array(bytes.prefix(next.width * next.height * 4)), width: next.width, height: next.height)
        if cachesStill, !next.moving {
            let size = CGSize(width: next.width - 2, height: next.height - 2)
            let key = PictureKey(size, colors, LoomWallpaperGradient.positions(phase))
            if let cached = cache[key] {
                shown = cached
                return (cached, false)
            }
            if cache.count >= 4 { cache.removeAll(keepingCapacity: true) }
            cache[key] = picture
        }
        shown = picture
        return (picture, next.moving)
    }
}
