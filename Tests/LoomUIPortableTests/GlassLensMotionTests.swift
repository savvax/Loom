@testable import LoomCore
@testable import LoomUI
import XCTest

final class GlassLensMotionTests: XCTestCase {
    func testTheBarStretchesAQuarterAsMuchInsideAsBeyondItsEdge() {
        let size = CGSize(width: 354, height: 62), start = CGPoint(x: 317, y: 31)
        let rest = LoomGlassTouchPlan.barStretch(size: size, start: start, point: start)
        XCTAssertEqual(rest.scaleX, 1 + LoomGlassTouchPlan.barLift(height: 62) / 354, accuracy: 1e-9)
        XCTAssertEqual([rest.scaleY, rest.tx, rest.ty], [rest.scaleX, 0, 0])
        let inside = LoomGlassTouchPlan.barStretch(size: size, start: start, point: CGPoint(x: 249, y: 31))
        XCTAssertEqual(inside.scaleX - rest.scaleX, 0.0019, accuracy: 0.0001)
        XCTAssertEqual(inside.scaleY - rest.scaleY, -0.0019, accuracy: 0.0001)
        XCTAssertEqual(inside.tx, -0.68, accuracy: 0.02)
        let edge = LoomGlassTouchPlan.barStretch(size: size, start: start, point: CGPoint(x: 0, y: 31))
        let beyond = LoomGlassTouchPlan.barStretch(size: size, start: start, point: CGPoint(x: -68, y: 31))
        XCTAssertEqual(beyond.tx - edge.tx, 4 * inside.tx, accuracy: 1e-9)
    }

    private typealias Grid = MetalGlassSegmentedLens.FrameGrid

    private let rest = CGRect(x: 10, y: 4, width: 40, height: 20), lifted = CGRect(x: 2, y: -4, width: 56, height: 36)

    private func numbers(_ frame: CGRect) -> [Double] { [frame.minX, frame.minY, frame.width, frame.height].map { Double($0) } }

    private func assert(_ springs: LoomGlassLensSprings, follow expected: [MetalGlassSpringValue], from start: Double, line: UInt = #line) {
        for time in stride(from: start, to: start + 1, by: 0.013) {
            let shown = numbers(springs.frame(at: time, grid: nil)) + [springs.progress(at: time, grid: nil)]
            var values = expected.map { $0.value(at: time) }
            values[2] = max(0, values[2])
            values[3] = max(0, values[3])
            values[4] = min(1, max(0, values[4]))
            for (a, b) in zip(shown, values) { XCTAssertEqual(a, b, accuracy: 1e-9, line: line) }
            XCTAssertEqual(springs.isSettled(at: time), expected.allSatisfy { $0.isSettled(at: time) }, line: line)
        }
    }

    func testAPlacedLensRestsAtOnce() {
        var springs = LoomGlassLensSprings()
        XCTAssertFalse(springs.isPlaced)
        springs.move(to: lifted, progress: 1, receipt: 0)
        springs.place(rest, progress: 0.5)
        XCTAssertTrue(springs.isPlaced)
        XCTAssertTrue(springs.isSettled(at: 0), "a placed lens drops what was waiting")
        XCTAssertEqual(springs.frame(at: 3, grid: nil), rest)
        XCTAssertEqual(springs.progress(at: 3, grid: nil), 0.5)
        springs.remove()
        XCTAssertFalse(springs.isPlaced)
    }

    func testPresentationPreservesCopiesAndMatchesIndividualSamples() {
        var source = LoomGlassLensSprings(followsTabs: true)
        source.place(rest, progress: 0)
        source.move(to: lifted.offsetBy(dx: 120, dy: 0), progress: 1, receipt: 1)
        var desktop = source, host = source, reference = source
        let grid = Grid(origin: 0, period: 1.0 / 60)
        for index in 0...120 {
            let t = 1 + Double(index) / 60
            let d = desktop.presentation(at: t)
            host.start(until: t)
            let m = host.presentation(at: t, grid: grid, still: false) { Double($0.midX) }
            reference.start(until: t)
            let plain = reference.frame(at: t, grid: nil)
            let shown = reference.flexed(plain, at: t, grid: nil)
            XCTAssertEqual(d.frame, shown)
            XCTAssertEqual(m.frame, shown)
            XCTAssertEqual(m.size, plain.size)
            XCTAssertEqual(d.optics, reference.optics(at: t, grid: nil))
            XCTAssertEqual(m.lift, reference.progress(at: t, grid: nil))
            XCTAssertEqual(d.moves, !reference.isSettled(at: t))
        }
        XCTAssertEqual(source.frame(at: 4, grid: nil), rest)
        XCTAssertFalse(source.isSettled(at: 4))
    }

    func testEveryPartFollowsTheSpringOfTheMove() {
        let moved = lifted.offsetBy(dx: 60, dy: 0)
        for (goal, progress, spring) in [(lifted, 1.0, MetalGlassSpring.lift), (moved, 1, .move)] {
            var springs = LoomGlassLensSprings()
            springs.place(rest, progress: 0)
            var expected = (numbers(rest) + [0]).map { MetalGlassSpringValue($0) }
            springs.move(to: goal, progress: progress, receipt: 5)
            springs.startQueued(replaying: true, grid: nil, timerTime: nil)
            for (i, value) in (numbers(goal) + [progress]).enumerated() { expected[i].retarget(value, spring: spring, at: 5, quantum: MetalGlassPress.clockStep) }
            assert(springs, follow: expected, from: 5)
            springs.move(to: goal.insetBy(dx: 8, dy: 8), progress: 0, receipt: 5.1)
            springs.startQueued(replaying: true, grid: nil, timerTime: nil)
            let center = expected[0].value(at: 5.1) + expected[2].value(at: 5.1) / 2
            let next: MetalGlassSpring = abs(center - Double(goal.midX)) > 1 ? .move : .drop
            for (i, value) in (numbers(goal.insetBy(dx: 8, dy: 8)) + [0]).enumerated() { expected[i].retarget(value, spring: next, at: 5.1, quantum: MetalGlassPress.clockStep) }
            assert(springs, follow: expected, from: 5.1)
        }
    }

    func testMovesWaitInOrderForTheirFrames() {
        var grid = Grid(origin: 0, period: 0.01)
        grid.noteFrame(target: 0.01, timestamp: 0)
        var springs = LoomGlassLensSprings()
        springs.place(rest, progress: 0)
        springs.move(to: lifted, progress: 1, receipt: 0.012)
        springs.move(to: rest, progress: 0, receipt: 0.032)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertFalse(springs.isSettled(at: 9))
        XCTAssertEqual(springs.frame(at: 9, grid: nil), rest, "nothing starts before its frame")
        let first = grid.target(after: 0.012, frames: 0)
        grid.noteFrame(target: first, timestamp: first - grid.period)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertEqual(springs.frame(at: 9, grid: nil), lifted)
        XCTAssertFalse(springs.isSettled(at: 9), "the second move is still waiting")
        let second = grid.target(after: 0.032, frames: 0)
        grid.noteFrame(target: second, timestamp: second - grid.period)
        springs.startQueued(replaying: false, grid: grid, timerTime: 9)
        XCTAssertEqual(springs.frame(at: 9, grid: nil), rest)
        XCTAssertTrue(springs.isSettled(at: 9))
    }

    func testWithoutAGridMovesWaitForTheTimer() {
        var springs = LoomGlassLensSprings()
        springs.place(rest, progress: 0)
        springs.move(to: lifted, progress: 1, receipt: 1)
        springs.startQueued(replaying: false, grid: nil, timerTime: nil)
        XCTAssertFalse(springs.isSettled(at: 20))
        springs.startQueued(replaying: false, grid: nil, timerTime: 3)
        XCTAssertEqual(springs.frame(at: 3, grid: nil).minX, rest.minX, accuracy: 0.5)
        XCTAssertTrue(springs.isSettled(at: 20))
    }

    func testATabTapStaysLiftedAndDropsTheSizeBeforeTheOptics() {
        var springs = LoomGlassLensSprings()
        springs.followsTabs = true
        let rest = CGRect(x: 0, y: 4, width: 70, height: 40), next = rest.offsetBy(dx: 140, dy: 0)
        springs.place(rest, progress: 0)
        func start() { springs.startQueued(replaying: true, grid: nil, timerTime: nil) }
        springs.move(to: next.insetBy(dx: -8, dy: -8), progress: 1, receipt: 10)
        start()
        springs.move(to: next, progress: 0, receipt: 10.06)
        start()
        XCTAssertGreaterThan(springs.progress(at: 10.21, grid: nil), 0.9)
        XCTAssertEqual(springs.optics(at: 10.4, grid: nil), 0.4, accuracy: 0.4)
        XCTAssertGreaterThan(springs.optics(at: 10.4, grid: nil), springs.progress(at: 10.4, grid: nil) + 0.05)
        XCTAssertEqual(springs.frame(at: 12, grid: nil).midX, next.midX, accuracy: 0.01)
        XCTAssertTrue(springs.isSettled(at: 13))
    }

    func testALensWithoutAFrameGridStartsEachMoveWhenItCame() {
        var springs = LoomGlassLensSprings(followsTabs: true)
        let next = rest.offsetBy(dx: 90, dy: 0), hold = 5 + 0.22
        springs.place(rest, progress: 0)
        springs.move(to: next.insetBy(dx: -8, dy: -8), progress: 1, receipt: 5)
        springs.move(to: next, progress: 0, receipt: 5.05)
        springs.start(until: 4.9)
        XCTAssertEqual(springs.frame(at: 4.9, grid: nil), rest)
        springs.start(until: hold - 0.01)
        XCTAssertEqual(springs.progress(at: hold - 0.01, grid: nil), 1, accuracy: 0.05)
        XCTAssertFalse(springs.isSettled(at: 20), "the drop is still waiting")
        springs.start(until: 6)
        XCTAssertLessThan(springs.progress(at: 6, grid: nil), 0.01, "the drop starts at its own time, not at the next frame")
        XCTAssertTrue(springs.isSettled(at: 9))
    }

    func testAMovingTabLensIsSquashedUntilItStops() {
        var springs = LoomGlassLensSprings(followsTabs: true)
        let rest = CGRect(x: 0, y: 4, width: 98, height: 40), next = rest.offsetBy(dx: 196, dy: 0).insetBy(dx: -8, dy: -8)
        func shown(_ time: Double) -> (plain: CGRect, shown: CGRect) {
            springs.start(until: time)
            let plain = springs.frame(at: time, grid: nil)
            return (plain, springs.flexed(plain, at: time, grid: nil))
        }
        springs.place(rest, progress: 0)
        springs.move(to: rest.insetBy(dx: -8, dy: -8), progress: 1, receipt: 0)
        springs.move(to: next, progress: 1, receipt: 0.3)
        var squashed = 0.0
        for frame in 0 ... 30 {
            let (plain, shown) = shown(0.3 + Double(frame) / 60)
            squashed = max(squashed, abs(Double(shown.width / plain.width) - 1))
        }
        XCTAssertGreaterThan(squashed, 0.02)
        XCTAssertFalse(springs.isSettled(at: 0.8))
        for frame in 31 ... 240 { _ = shown(0.3 + Double(frame) / 60) }
        XCTAssertTrue(springs.isSettled(at: 4.4))
        XCTAssertEqual(shown(4.4).shown, next)
        springs.move(to: rest, progress: 1, receipt: 4.5)
        for frame in 0 ... 6 { _ = shown(4.5 + Double(frame) / 60) }
        springs.place(rest, progress: 0)
        XCTAssertTrue(springs.isSettled(at: 4.6), "a placed lens has no shape left from its last move")
        XCTAssertEqual(shown(4.6).shown, rest)
    }
}

final class TabGroupStretchTests: XCTestCase {
    func testBarGlowFollowsApplesLevelsForItsHeight() {
        for (height, big, little, side) in [(62.0, 0.8448, 0.2845, 93.0), (51, 0.9397, 0.294, 76.5), (27, 1, 0.3, 40.5)] {
            let glow = LoomGlassTouchPlan.barGlow(height: height)
            XCTAssertEqual(glow.bigGlowLevel, big, accuracy: 1e-4)
            XCTAssertEqual(glow.glowLevel, little, accuracy: 1e-4)
            XCTAssertEqual(glow.glowBaseSize, side)
            XCTAssertEqual(glow.glowLimit, MetalGlassPress.glowClamp)
            XCTAssertTrue(glow.glowIsWhite)
            XCTAssertEqual(glow.dragGlowDistance, 50)
        }
    }

    func testBarGlowSpotIsWhiteAndAControlKeepsItsTint() throws {
        let frame = CGRect(x: 0, y: 0, width: 360, height: 62)
        for white in [true, false] {
            var state = MetalGlassPress.State(scale: 1, glowCenter: CGPoint(x: 180, y: 31), glowSize: 93, glowOpacity: 0.28, bigGlowOpacity: 0.84, active: true)
            state.glowIsWhite = white
            let spot = try XCTUnwrap(MetalGlassVibrant.glows(state, shape: frame, map: { $0 }, scale: 1, radius: 31, dark: true).last)
            XCTAssertEqual(spot.matrix, white ? MetalGlassPress.whiteGlowMatrix : MetalGlassPress.littleGlowMatrixDark)
        }
    }
}
