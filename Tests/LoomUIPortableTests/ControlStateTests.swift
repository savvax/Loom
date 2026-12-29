import XCTest
@testable import LoomCore
@testable import LoomUI

final class ControlStateTests: XCTestCase {
    func testOnlyTheCurrentBusyPeriodCanAnnounceLoadingAndDone() {
        var state = LoomBusyAnnouncement()
        guard case let .schedule(first) = state.update(busy: true, generation: 1) else { return XCTFail() }
        XCTAssertEqual(state.update(busy: false, generation: 2), .none)
        guard case let .schedule(second) = state.update(busy: true, generation: 3) else { return XCTFail() }
        XCTAssertFalse(state.beginSpeaking(first))
        XCTAssertEqual(state.update(busy: true, generation: 4), .none)
        XCTAssertEqual(state.seenGeneration, 4)
        XCTAssertTrue(state.beginSpeaking(second))
        XCTAssertEqual(state.update(busy: false, generation: 5), .done)
        XCTAssertEqual(state.update(busy: false, generation: 6), .none)
    }

    func testCubeSettlesOnlyOnArrivalAtAnEndpoint() throws {
        let cube = try XCTUnwrap(LoomCubeState(.record([
            "direction": .string("left"), "progress": .double(1.2), "settle": .bool(true),
            "box": .list([.int(2), .int(3), .int(100), .int(80)])
        ])))
        XCTAssertEqual(cube.direction, -1)
        XCTAssertEqual(cube.box, CGRect(x: 2, y: 3, width: 100, height: 80))
        XCTAssertEqual(cube.progress, 1)
        XCTAssertFalse(cube.shouldSettle(from: nil))
        XCTAssertFalse(cube.shouldSettle(from: 1))
        XCTAssertTrue(cube.shouldSettle(from: 0.25))
        XCTAssertEqual(cube.faceOpacity(0, at: 0.25), 0.75)
        XCTAssertEqual(cube.faceOpacity(1, at: 0.25), 0.25)
        let middle = try XCTUnwrap(LoomCubeState(.record(["progress": .double(0.5), "settle": .bool(true)])))
        XCTAssertFalse(middle.shouldSettle(from: 0))
    }

    func testStepOptionsPreserveImageLabelsAndReadMarkerPairs() {
        let steps = LoomStepOption.read(.list([
            .record(["image": .string("moon"), "label": .string("Night")]),
            .string("Auto")
        ]))
        XCTAssertEqual(steps, [
            LoomStepOption(title: "", image: "moon", label: "Night"),
            LoomStepOption(title: "Auto", image: "", label: "Auto")
        ])
        XCTAssertEqual(LoomStepOption.markers(.list([.int(12), .int(20)])), [12, 20])
    }
}
