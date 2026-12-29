import LoomCore
import XCTest

final class StepSliderGeometryTests: XCTestCase {
    func testStepsAreReadFromTextAndRecords() {
        let options = LoomStepOption.read(.list([.string("1h"), .record(["title": .string("1d"), "image": .string("day")]), .record(["label": .string("1 week")])]))
        XCTAssertEqual(options.map(\.title), ["1h", "1d", ""])
        XCTAssertEqual(options.map(\.image), ["", "day", ""])
        XCTAssertEqual(options.map(\.label), ["1h", "1d", "1 week"])
        XCTAssertTrue(LoomStepOption.read(.null).isEmpty)
        XCTAssertEqual(LoomStepOption.markers(.list([.int(11), .double(15)])), [11, 15])
        XCTAssertEqual(LoomStepOption.markers(.list([.int(11)])), [])
        XCTAssertEqual(LoomStepOption.markers(.list([.int(11), .string("large")])), [])
    }
}
