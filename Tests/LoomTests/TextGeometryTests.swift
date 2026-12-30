import Foundation
import LoomGeometry
import XCTest
@testable import LoomCore

final class TextGeometryTests: XCTestCase {
    func testAPathSpecClampsItsNumbers() throws {
        XCTAssertNil(LoomTextPathSpec(.string("x")))
        let spec = try XCTUnwrap(LoomTextPathSpec(.record(["speed": .double(99_999), "repeat": .int(20), "radius": .double(-4), "anchor": .string("center")])))
        XCTAssertEqual(spec.speed, 10_000)
        XCTAssertEqual(spec.copies, 8)
        XCTAssertEqual(spec.radius, 0)
        XCTAssertTrue(spec.centered)
        XCTAssertNil(spec.rect)
    }

    func testStreamedTextKeepsWholeWords() {
        XCTAssertEqual(LoomStreamedText.sharedPrefix("one two", "one two three"), 7)
        XCTAssertEqual(LoomStreamedText.sharedPrefix("one two", "one ten"), 4)
        XCTAssertEqual(LoomStreamedText.sharedPrefix("", "one"), 0)
        XCTAssertTrue(LoomStreamedText.isNumericUpdate("12:34 left", "9:05 left"))
        XCTAssertFalse(LoomStreamedText.isNumericUpdate("12 left", "12 right"))
    }
}
