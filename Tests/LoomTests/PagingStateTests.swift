import LoomCore
import XCTest

final class PagingStateTests: XCTestCase {
    func testACopiedGestureCanDeclineTheFirstMoveIndependently() {
        var gesture = LoomPagingState()
        func move(_ state: inout LoomPagingState, _ x: Double, _ accepts: Bool) -> LoomPagingState.Step {
            state.handle(momentumActive: false, momentumEnded: false, phaseEmpty: false, phaseBegins: x == 0, phaseBegan: x == 0, phaseEnded: false, phaseCancelled: false, scrollingDeltaX: x, scrollingDeltaY: 0, timestamp: 1, inverted: true, canBegin: { _ in accepts }).step
        }
        XCTAssertEqual(move(&gesture, 0, false), .none)
        var other = gesture
        XCTAssertEqual(move(&gesture, 12, true), .begin(12))
        XCTAssertEqual(move(&other, 12, false), .none)
        XCTAssertEqual(move(&gesture, 3, false), .track(3))
        XCTAssertFalse(other.isPaging)
    }

    func testSwipeCallbackReleaseAndMomentum() {
        var state = LoomPagingState()
        func send(_ time: Double, x: Double = 0, y: Double = 0, began: Bool = false, ended: Bool = false,
                  momentum: Bool = false, momentumEnded: Bool = false, canBegin: (Double) -> Bool = { _ in true })
            -> (consumed: Bool, step: LoomPagingState.Step) {
            state.handle(momentumActive: momentum, momentumEnded: momentumEnded, phaseEmpty: momentum,
                         phaseBegins: began, phaseBegan: began, phaseEnded: ended, phaseCancelled: false,
                         scrollingDeltaX: x, scrollingDeltaY: y, timestamp: time, inverted: false, canBegin: canBegin)
        }

        XCTAssertFalse(state.isPaging)
        let zero = send(1, began: true)
        XCTAssertFalse(zero.consumed)
        XCTAssertEqual(zero.step, .none)
        let begin = send(1.02, x: -20, y: 2) { $0 > 0 }
        XCTAssertTrue(begin.consumed)
        XCTAssertEqual(begin.step, .begin(20))
        XCTAssertTrue(state.isPaging)
        let track = send(1.04, x: -10)
        XCTAssertTrue(track.consumed)
        XCTAssertEqual(track.step, .track(10))
        let release = send(1.06, ended: true)
        XCTAssertFalse(release.consumed)
        XCTAssertFalse(state.isPaging)
        guard case let .release(velocity) = release.step else { return XCTFail("Expected release") }
        XCTAssertEqual(velocity, 750, accuracy: 1e-6)
        let mid = send(1.08, momentum: true)
        XCTAssertTrue(mid.consumed)
        XCTAssertEqual(mid.step, .none)
        XCTAssertTrue(send(1.1, momentum: true, momentumEnded: true).consumed)
        XCTAssertFalse(send(1.12, momentum: true).consumed)
    }

    func testInvertedGestureAndCancellation() {
        var state = LoomPagingState()
        func send(_ x: Double, _ y: Double, at time: Double, began: Bool = false, cancelled: Bool = false)
            -> (consumed: Bool, step: LoomPagingState.Step) {
            state.handle(momentumActive: false, momentumEnded: false, phaseEmpty: false,
                         phaseBegins: began, phaseBegan: began, phaseEnded: false, phaseCancelled: cancelled,
                         scrollingDeltaX: x, scrollingDeltaY: y, timestamp: time, inverted: true, canBegin: { _ in true })
        }

        _ = send(2, 15, at: 2, began: true)
        XCTAssertFalse(state.isPaging)
        let ignored = send(30, 0, at: 2.02)
        XCTAssertFalse(ignored.consumed)
        XCTAssertEqual(ignored.step, .none)
        let begin = send(15, 1, at: 3, began: true)
        XCTAssertTrue(begin.consumed)
        XCTAssertEqual(begin.step, .begin(15))
        let cancel = send(0, 0, at: 3.05, cancelled: true)
        XCTAssertTrue(cancel.consumed)
        XCTAssertEqual(cancel.step, .cancel)
    }

    func testFingerDeltaAndOptionalNeighbor() {
        XCTAssertEqual(LoomPagingState.fingerDelta(scrollingDeltaX: 12, inverted: true), 12)
        XCTAssertEqual(LoomPagingState.fingerDelta(scrollingDeltaX: 12, inverted: false), -12)
        XCTAssertEqual(LoomPagingState.neighbor(of: 1, offset: 10), 0)
        XCTAssertEqual(LoomPagingState.neighbor(of: 1, offset: -10), 2)
        XCTAssertNil(LoomPagingState.neighbor(of: 1, offset: 0))
    }

    func testOffsetAndTargetAcrossTheBridge() {
        XCTAssertEqual(LoomPagingState.offset(0, adding: -250, selected: 1, count: 3, width: 200), -200)
        XCTAssertEqual(LoomPagingState.target(selected: 1, offset: 10, width: 200, velocity: 300), 0)
        XCTAssertEqual(LoomPagingState.releaseTarget(
            startedAt: 1, selected: 1, count: 3, disabled: false, offset: -80, width: 200, velocity: 0
        ), 2)
        XCTAssertEqual(LoomPagingState.releaseTarget(
            startedAt: nil, selected: 1, count: 3, disabled: false, offset: -80, width: 200, velocity: 0
        ), 1)
    }
}
