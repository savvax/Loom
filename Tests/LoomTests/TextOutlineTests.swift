import LoomGeometry
import XCTest
@testable import LoomCore

final class TextOutlineTests: XCTestCase {
    func testGlyphPositionsAreCentredOnTheFullAdvanceAndFlippedAtTheBaseline() {
        let transform = LoomTextMeasure.outlineTransform(at: LoomPoint(x: 4.25, y: -1.5), advance: 17.5)
        XCTAssertEqual(LoomPoint.zero.applying(transform), LoomPoint(x: -4.5, y: 1.5))
        XCTAssertEqual(LoomPoint(x: 2, y: 7).applying(transform), LoomPoint(x: -2.5, y: -5.5))
    }
}
