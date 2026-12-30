import AppKit
import LoomCoreAnimation
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class LayerScrollFrameRateTests: LoomUITestCase {
    private func makeView(visible: Bool) throws -> (LoomView, Element) {
        let source = #"""
        ScrollView {
            VStack(spacing: 0) {
                for r in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20] key r {
                    Rect().frame(height: 100).fillWidth()
                }
            }
        }
        """#
        let view = try loomView(source, width: 300, height: 400, encoded: true)
        shown(view)
        let clock = LoomFrameClock(view: view)
        clock.visibilityOverride = visible
        view.frameClock = clock
        var scroll: Element?
        view.runtime.root.forEachDescendant { if $0.kind == .scroll, scroll == nil { scroll = $0 } }
        if view.runtime.root.kind == .scroll { scroll = view.runtime.root }
        return (view, try XCTUnwrap(scroll))
    }

    func testFastRangeOnlyOnHighRefreshScreensOutsideLowPower() {
        guard #available(macOS 12.0, *) else { return }
        XCTAssertEqual(LoomFrameRatePreference.fast(screenRate: 120, lowPower: false), LoomFrameRatePreference(minimum: 80, maximum: 120, preferred: 120))
        XCTAssertEqual(LoomFrameRatePreference.fast(screenRate: 144, lowPower: false), LoomFrameRatePreference(minimum: 80, maximum: 120, preferred: 120))
        XCTAssertNil(LoomFrameRatePreference.fast(screenRate: 60, lowPower: false))
        XCTAssertNil(LoomFrameRatePreference.fast(screenRate: 120, lowPower: true))
    }

    func testScrollSubscriberRequestsFastRangeAndStopsWhenIdle() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1), at: .zero, scrolling: e))
        XCTAssertTrue(motion.isMoving)
        XCTAssertEqual(view.frameClock?.subscriberCount, 1)
        let screenRate = Float(view.window?.screen?.maximumFramesPerSecond ?? 60)
        let expected = LoomFrameRatePreference.fast(screenRate: screenRate, lowPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
        XCTAssertEqual(view.frameClock?.ratePreference, expected)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 4), at: .zero, scrolling: e))
        let deadline = Date().addingTimeInterval(1)
        while motion.isMoving, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
            motion.tick(1.0 / 120)
        }
        XCTAssertFalse(motion.isMoving)
        XCTAssertEqual(view.frameClock?.subscriberCount, 0)
    }

    func testTouchDownHoldsTheFastRateUntilTheFingersLift() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        let fast = LoomFrameRatePreference.fast(screenRate: Float(view.window?.screen?.maximumFramesPerSecond ?? 60), lowPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 128), at: .zero, scrolling: e))
        XCTAssertTrue(motion.isMoving, "touch-down starts the scroll frames before the fingers move")
        XCTAssertEqual(view.frameClock?.ratePreference, fast)
        motion.tick(1.0 / 120)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1, y: -10), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        motion.tick(1.0 / 120)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 4), at: .zero, scrolling: e))
    }

    func testATouchWithoutMovementReleasesTheRateAndTheFrames() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 128), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 8), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 128), at: .zero, scrolling: e))
        let deadline = Date().addingTimeInterval(1.5)
        while motion.isMoving, Date() < deadline {
            RunLoop.current.run(until: Date().addingTimeInterval(0.02))
            motion.tick(1.0 / 120)
        }
        XCTAssertFalse(motion.isMoving, "resting fingers keep the frames for the gesture hold only")
        XCTAssertEqual(view.frameClock?.subscriberCount, 0)
    }

    func testTheFirstMovementAfterTouchDownLandsInTheNextFrame() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        var observed = 0
        view.addScrollObserver { _ in observed += 1 }
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 128), at: .zero, scrolling: e))
        motion.tick(1.0 / 120)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1, y: -10), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 0, "with frames ticking, the gesture's start waits for the display frame")
        XCTAssertEqual(observed, 0)
        motion.tick(1.0 / 120)
        XCTAssertGreaterThan(e.scrollOffset.y, 0)
        XCTAssertEqual(observed, 1)
    }

    func testTouchDownKeepsTheOldPathWhenTheHoldIsOff() throws {
        guard #available(macOS 14.0, *) else { return }
        LoomLayerScrollMotion.holdsGestureRate = false
        defer { LoomLayerScrollMotion.holdsGestureRate = true }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 128), at: .zero, scrolling: e))
        XCTAssertFalse(motion.isMoving)
    }

    func testSteadyWheelDeltasApplyOncePerFrame() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1), at: .zero, scrolling: e))
        var observed = 0
        view.addScrollObserver { _ in observed += 1 }
        for _ in 0..<4 { XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e)) }
        XCTAssertEqual(e.scrollOffset.y, 0)
        motion.tick(1.0 / 120)
        XCTAssertEqual(e.scrollOffset.y, 40)
        XCTAssertEqual(observed, 1)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -5), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 4), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 45)
    }

    func testQueuedDeltasAfterASlowGestureStartWaitForTheDisplayFrame() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        var offsets: [CGFloat] = []
        view.addScrollObserver { offsets.append($0.scrollOffset.y) }
        view.addLiveScrollObserver { _, started in
            if started { Thread.sleep(forTimeInterval: 0.015) }
        }
        let start = try continuousWheel(phase: 1, y: -10)
        let first = try continuousWheel(phase: 2, y: -10)
        let second = try continuousWheel(phase: 2, y: -10)
        XCTAssertTrue(motion.wheel(start, at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(first, at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(second, at: .zero, scrolling: e))
        XCTAssertEqual(offsets, [10])
        XCTAssertEqual(e.scrollOffset.y, 10)
        motion.tick(1.0 / 120)
        XCTAssertEqual(offsets, [10, 30])
        XCTAssertEqual(e.scrollOffset.y, 30)
    }

    func testAGestureStepDoesNotWaitForTheFirstTickOfANewFrameSubscription() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1), at: .zero, scrolling: e))
        Thread.sleep(forTimeInterval: 0.012)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 10, "a step a frame after the gesture began is applied before the first tick arrives")
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 10, "steps within the same frame still coalesce")
        motion.tick(1.0 / 120)
        XCTAssertEqual(e.scrollOffset.y, 20)
        Thread.sleep(forTimeInterval: 0.012)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 20, "once frames tick, steps wait for the next frame")
    }

    func testWheelCanReverseAwayFromAnEdgeInTheSameFrame() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        var observed = 0
        view.addScrollObserver { _ in observed += 1 }

        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 0, y: 60), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 0, y: -40), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 0)
        motion.tick(1.0 / 120)
        XCTAssertEqual(e.scrollOffset.y, 40)
        XCTAssertEqual(observed, 1)

        let maximum = e.maxScrollOffset
        view.scroll(e, toOffset: maximum, animated: false)
        observed = 0
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 0, y: -60), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 0, y: 40), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, maximum)
        motion.tick(1.0 / 120)
        XCTAssertEqual(e.scrollOffset.y, maximum - 40)
        XCTAssertEqual(observed, 1)
    }

    func testWheelAppliesImmediatelyWhenFramesCannotRun() throws {
        let (view, e) = try makeView(visible: false)
        let motion = view.layerScrollMotion
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: -10), at: .zero, scrolling: e))
        XCTAssertEqual(e.scrollOffset.y, 10)
        XCTAssertFalse(motion.isMoving)
    }

    func testOverscrollSpringRunsOnScrollLink() throws {
        guard #available(macOS 14.0, *) else { return }
        let (view, e) = try makeView(visible: true)
        let motion = view.layerScrollMotion
        var clock = 1000.0
        motion.glide.now = { clock }
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 1), at: .zero, scrolling: e))
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 2, y: 60), at: .zero, scrolling: e))
        motion.tick(1.0 / 120)
        XCTAssertLessThan(e.overscrollY, 0)
        XCTAssertTrue(motion.wheel(try continuousWheel(phase: 4), at: .zero, scrolling: e))
        for _ in 0..<240 where e.overscrollY != 0 {
            clock += 1.0 / 120
            motion.tick(1.0 / 120)
        }
        XCTAssertEqual(e.overscrollY, 0)
    }
}
