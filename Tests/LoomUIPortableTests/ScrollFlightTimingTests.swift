import XCTest
@testable import LoomUI

final class ScrollFlightTimingTests: XCTestCase {
    func testPinFlightSamplesElapsedTimeAndPreservesOvershoot() {
        let path = LoomScrollFlightTiming.pinTrack(from: 40, begin: 2, end: 2.03125) { elapsed in
            elapsed * 40
        }
        XCTAssertEqual(path.times, [2, 2.0078125, 2.015625, 2.0234375, 2.03125])
        XCTAssertEqual(path.offsets, [-40, -27.5, -15, -2.5, 10])
    }

    func testShortPinFlightIncludesBothEndpoints() {
        let path = LoomScrollFlightTiming.pinTrack(from: -12, begin: 3, end: 3.00390625) { $0 * 256 }
        XCTAssertEqual(path.times, [3, 3.00390625])
        XCTAssertEqual(path.offsets, [12, 0])
        let stopped = LoomScrollFlightTiming.pinTrack(from: 5, begin: 0, end: 0) { _ in 0 }
        XCTAssertEqual(stopped.times, [0, 0])
        XCTAssertEqual(stopped.offsets, [-5, -5])
    }

    func testCriticalSpringClampsMinimumDuration() {
        let clamped = LoomScrollFlightTiming.criticalSpring(duration: 0.01)
        let floor = LoomScrollFlightTiming.criticalSpring(duration: 0.05)
        XCTAssertEqual(clamped, floor)
        let w = LoomLayerScrolling.scrollSettle / 0.05
        XCTAssertEqual(floor.mass, 1)
        XCTAssertEqual(floor.initialVelocity, 0)
        XCTAssertEqual(floor.stiffness, CGFloat(w * w), accuracy: 1e-4)
        XCTAssertEqual(floor.damping, CGFloat(2 * w), accuracy: 1e-4)

        let normal = LoomScrollFlightTiming.criticalSpring(duration: 0.4)
        let wn = LoomLayerScrolling.scrollSettle / 0.4
        XCTAssertEqual(normal.stiffness, CGFloat(wn * wn), accuracy: 1e-4)
        XCTAssertEqual(normal.damping, CGFloat(2 * wn), accuracy: 1e-4)
    }
}
