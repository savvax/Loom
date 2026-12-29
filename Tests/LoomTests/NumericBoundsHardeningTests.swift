import Foundation
import XCTest
@testable import LoomCore

final class NumericBoundsHardeningTests: XCTestCase {
    func testWallpaperLayoutPointsStayFiniteForDegenerateSizesAndRotations() {
        let sizes = [
            CGSize.zero,
            CGSize(width: 100, height: 0),
            CGSize(width: 0, height: 100),
            CGSize(width: CGFloat.nan, height: 10),
            CGSize(width: 10, height: CGFloat.infinity),
        ]
        for size in sizes {
            for angle in [CGFloat(0), 45, 90, 180, CGFloat.nan, CGFloat.infinity] {
                let (start, end) = LoomWallpaperLayout.points(size: size, rotation: angle)
                XCTAssertTrue(start.x.isFinite && start.y.isFinite)
                XCTAssertTrue(end.x.isFinite && end.y.isFinite)
            }
        }
        XCTAssertNil(LoomWallpaperLayout.canvas(.list([.double(.infinity), .double(100)]), screen: CGSize(width: 100, height: 100)))
        XCTAssertNil(LoomWallpaperLayout.canvas(.list([.double(.nan), .double(100)]), screen: CGSize(width: 100, height: 100)))
    }

    func testPieChartHoverFrameClampsExtremeAndNonFiniteTimes() {
        var hover = PieChartHover()
        hover.retarget(["a", "b"], selected: "a", at: 10)
        XCTAssertGreaterThan(hover.frames, 1)
        XCTAssertEqual(hover.frame(at: 1e20), hover.frames - 1)
        XCTAssertEqual(hover.frame(at: -1e20), 0)
        XCTAssertEqual(hover.frame(at: .infinity), hover.frames - 1)
        XCTAssertEqual(hover.frame(at: -.infinity), 0)
        XCTAssertEqual(hover.frame(at: .nan), 0)
    }

    func testPointerTransformColorIndexClampsExtremeValues() {
        var motion = LoomPointerTransformState()
        let spec = LoomPointerTransformSpec(value: .record(["raw": .bool(true)]))
        motion.pose = SIMD3(1e25, 0, 1)
        XCTAssertEqual(motion.colorIndex(spec: spec, count: 5), 4)
        motion.pose = SIMD3(-1e25, 0, 1)
        XCTAssertEqual(motion.colorIndex(spec: spec, count: 5), 0)
    }

    func testFormatFileSizeHandlesNonFiniteInputSafely() {
        let locale = Locale(identifier: "en_US")
        _ = LoomFormatters.formatFileSize(.infinity, locale: locale)
        _ = LoomFormatters.formatFileSize(.nan, locale: locale)
    }
}
