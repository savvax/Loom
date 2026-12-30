import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class NavigationResumeTests: XCTestCase {
    private func make() throws -> (LoomView, NSWindow, Element) {
        let view = try loomView(#"""
        state ids = range(0, 400)
        state tick = 0
        ZStack(alignment: .topLeading) {
            ScrollView {
                List(spacing: 0) {
                    for i in ids key i {
                        Rect().fill(i % 2 == 0 ? "#3366cc" : "#66cc33").frame(height: 40).fillWidth().id("row_\(i)")
                    }
                }.fillWidth()
            }.fillWidth().fillHeight().id("feed")
            Text("tick \(tick)").id("tick")
        }.fillWidth().fillHeight()
        """#, width: 300, height: 400, encoded: true)
        let window = makeWindow(view, style: [.titled])
        view.updateNow()
        let scroll = try XCTUnwrap(view.firstScroll())
        return (view, window, scroll)
    }

    private func pump(_ seconds: Double) {
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.004))
        }
    }

    private func update(_ view: LoomView, _ tick: Int) {
        view.runtime.set("tick", .int(tick))
        view.updateNow()
    }

    func testFarFlightHitsTheMovingRowAndReplacesItsTrack() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        let linear = LoomTiming.named("linear")
        view.scroll(scroll, toOffset: 3200, animated: true, duration: 10, timing: linear)
        XCTAssertEqual(scroll.scrollOffset.y, 3200)
        let hit = view.hit(scroll, CGPoint(x: 100, y: 20)) { $0.style.id.hasPrefix("row_") == true }
        XCTAssertEqual(hit?.0.style.id, "row_70")
        let before = view.visualScrollOffset(of: scroll).y
        view.scroll(scroll, toOffset: 3000, animated: true, duration: 10, timing: linear)
        XCTAssertEqual(view.visualScrollOffset(of: scroll).y, before, accuracy: 2)
        view.scroll(scroll, toOffset: 0, animated: false)
        XCTAssertNil(view.scrollFlight(of: scroll))
    }

    func testFlightSamplesOnlyThePreparedWindows() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        let layer = try XCTUnwrap(scroll.renderObject as? ScrollLayer)
        layer.content.speed = 0
        layer.content.timeOffset = 10
        view.scroll(scroll, toOffset: 12000, animated: true, duration: 1, timing: .named("linear"))
        let renders = view.renderer.renders
        let measures = view.layoutEngine.measureCount
        XCTAssertNil(view.element(id: "row_150"))
        for frame in 0..<60 {
            layer.content.timeOffset = 10 + Double(frame) / 60
            let expected = 11600 + CGFloat(frame) * 400 / 60
            XCTAssertEqual(view.visualScrollOffset(of: scroll).y, expected, accuracy: 0.01)
            XCTAssertEqual(scroll.scrollOffset.y, 12000)
            XCTAssertEqual(view.renderer.renders, renders)
            XCTAssertEqual(view.layoutEngine.measureCount, measures)
        }
        XCTAssertEqual(layer.content.animationKeys()?.filter { $0.hasPrefix("loom.scroll.") }.count, 1)
    }

    func testRepeatedDestinationJoinsTheExistingFlight() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        view.scroll(scroll, toOffset: 3200, animated: true, duration: 2)
        var delay: Double?
        view.scheduleScrollCompletion = { interval, _ in delay = interval }
        var completed = false
        view.scroll(scroll, toOffset: 3200, animated: true) { _ in completed = true }
        XCTAssertFalse(completed)
        XCTAssertGreaterThan(try XCTUnwrap(delay), 1)
    }

    func testBottomFlightRetargetsOnInsertWithoutMovingItsDeadline() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        view.scroll(scroll, toOffset: scroll.maxScrollOffset, animated: true, duration: 2, timing: .named("linear"))
        let end = CACurrentMediaTime() + (try XCTUnwrap(view.scrollFlight(of: scroll))).remaining
        let before = view.visualScrollOffset(of: scroll).y
        view.runtime.set("ids", .list((0..<401).map { .int($0) }))
        view.updateNow()
        XCTAssertEqual(scroll.scrollOffset.y, scroll.maxScrollOffset, accuracy: 0.5)
        XCTAssertEqual(CACurrentMediaTime() + (try XCTUnwrap(view.scrollFlight(of: scroll))).remaining, end, accuracy: 0.01)
        XCTAssertEqual(view.visualScrollOffset(of: scroll).y, before, accuracy: 10)
    }

    func testADocumentUpdateDuringAnAnimatedScrollReportsNoScroll() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        var reports = 0
        _ = view.addScrollObserver { _ in reports += 1 }
        view.scroll(scroll, toOffset: 3000, animated: true, duration: 0.4)
        XCTAssertGreaterThan(reports, 0, "the animated scroll itself is reported")
        pump(0.1)
        XCTAssertNotNil(view.scrollFlight(of: scroll))
        reports = 0
        update(view, 1)
        XCTAssertEqual(reports, 0, "re-rendering mid-animation is not a scroll")
        XCTAssertEqual(scroll.scrollOffset.y, 3000, accuracy: 0.5)
        XCTAssertEqual(view.element(id: "tick")?.style.text, "tick 1")
    }

    func testDocumentUpdatesKeepTheAnimatedScrollEndTime() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        view.scroll(scroll, toOffset: 3000, animated: true, duration: 0.3)
        let end = CACurrentMediaTime() + (try XCTUnwrap(view.scrollFlight(of: scroll))).remaining
        let deadline = Date().addingTimeInterval(1.5)
        var tick = 0
        while CACurrentMediaTime() < end + 0.12, Date() < deadline {
            pump(0.03)
            tick += 1
            update(view, tick)
            if let flight = view.scrollFlight(of: scroll) {
                XCTAssertLessThanOrEqual(CACurrentMediaTime() + flight.remaining, end + 0.01, "update \(tick) moved the end of the scroll")
            }
        }
        XCTAssertGreaterThan(tick, 5)
        XCTAssertNil(view.scrollFlight(of: scroll), "the scroll ended on time while updates kept coming")
        XCTAssertEqual(scroll.scrollOffset.y, 3000, accuracy: 0.5)
    }

    func testAnInstantScrollDuringAnAnimatedScrollIsNotUndoneByTheNextUpdate() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        view.scroll(scroll, toOffset: 3000, animated: true, duration: 0.4)
        pump(0.1)
        XCTAssertNotNil(view.scrollFlight(of: scroll))
        view.scroll(scroll, toOffset: 600, animated: false)
        XCTAssertEqual(scroll.scrollOffset.y, 600, accuracy: 0.5)
        update(view, 1)
        XCTAssertEqual(scroll.scrollOffset.y, 600, accuracy: 0.5, "the update kept the instant scroll")
        pump(0.5)
        update(view, 2)
        XCTAssertEqual(scroll.scrollOffset.y, 600, accuracy: 0.5)
    }

    func testAnUpdateDuringAnAnimatedScrollStillLandsOnTheTarget() throws {
        let (view, window, scroll) = try make()
        defer { window.close() }
        let display = ListTestRenderer.offscreen(view.layer)
        defer { withExtendedLifetime(display) {} }
        view.scroll(scroll, toOffset: 3000, animated: true, duration: 0.3)
        pump(0.08)
        update(view, 1)
        XCTAssertEqual(scroll.scrollOffset.y, 3000, accuracy: 0.5)
        XCTAssertNotNil(view.scrollFlight(of: scroll), "the resumed scroll is still animating")
        pump(0.4)
        XCTAssertNil(view.scrollFlight(of: scroll))
        XCTAssertEqual(scroll.scrollOffset.y, 3000, accuracy: 0.5)
    }
}
