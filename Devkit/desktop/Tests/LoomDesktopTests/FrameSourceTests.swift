@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class FrameSourceTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 200, height: 100) }
    override var holdsClock: Bool { true }
    private let point = CGPoint(x: 50, y: 50)
    private let parent = "state shown = true\nVStack { if shown { Media(\"screen:child\").frame(width: 200, height: 100) } }"

    private func play(_ screen: Screen, _ times: [Double]) -> [Double?] {
        times.map { time in
            screen.frame(size, scale: 1, time: time)
            return screen.runtime.value(of: "ms")?.asDouble
        }
    }

    func testFrameSourceFollowsTheFramesOfTheWindow() throws {
        let screen = try make("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.1, 0.2, 0.25]), [0, 100, 200, 250])
    }

    func testALongPauseCountsAsAQuarterOfASecond() throws {
        let screen = try make("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.1, 60, 60.1]), [0, 100, 350, 450])
    }

    func testFrameSourceKeepsItsOwnRate() throws {
        let screen = try make("import time\nstate ms = 0 from time.frame(10)\nText(\"\\(ms)\")")
        XCTAssertEqual(play(screen, [0, 0.05, 0.1, 0.15, 0.2]), [0, 0, 100, 100, 200])
    }

    func testAnOffscreenLoopInAGrandchildDoesNotWakeTheWindow() throws {
        let window = try make(parent), child = try make(parent)
        let leaf = try make(##"ZStack { Rect().fill("#008844").frame(width: 8, height: 8).offset(x: 500).keyframes(opacity: [1, 0.2], duration: 1, repeat: true) }.fillWidth().fillHeight()"##)
        for (host, page) in [(window, child), (child, leaf)] { host.embedded = { _ in page } }
        leaf.painter.glass.keyWindow = { true }
        for time in [1.0, 1.02, 2] {
            window.frame(size, scale: 1, time: time)
            XCTAssertNil(try XCTUnwrap(leaf.hostedPage).nextWake)
        }
    }

    func testEmbeddedFrameSourcesPauseWhenTheirAncestorIsHidden() throws {
        for maxFps in [0, 10] {
            let window = try make(parent)
            let source = "import time\nstate ms = 0 from time.frame(\(maxFps))"
            let child = try make("\(source)\nMedia(\"screen:grandchild\").frame(width: 200, height: 100)")
            let grandchild = try make("\(source)\nText(\"\\(ms)\")")
            window.embedded = { $0 == "screen:child" ? child : nil }
            child.embedded = { $0 == "screen:grandchild" ? grandchild : nil }

            func frame(_ time: Double, expecting ms: Double) {
                window.frame(size, scale: 1, time: time)
                XCTAssertEqual(child.runtime.value(of: "ms")?.asDouble, ms, "child at \(time), maxFps \(maxFps)")
                XCTAssertEqual(grandchild.runtime.value(of: "ms")?.asDouble, ms, "grandchild at \(time), maxFps \(maxFps)")
            }

            frame(0, expecting: 0)
            frame(0.1, expecting: 100)
            window.show(["shown": .bool(false)])
            frame(0.2, expecting: 100)
            window.show(["shown": .bool(true)])
            frame(5, expecting: 100)
            frame(5.05, expecting: maxFps == 0 ? 150 : 100)
            frame(5.1, expecting: 200)
            frame(60, expecting: 450)
        }
    }

    func testRateLimitedEmbeddedFrameSourceKeepsVisibleTimeAcrossShortPauses() throws {
        let window = try make(parent)
        let child = try make("""
        import time
        state started = false
        state ms = 0 from time.frame(10, 0, true, true)
        state fresh = 0 from time.frame(0, 0, started)
        Text("\\(ms)")
        """)
        window.embedded = { $0 == "screen:child" ? child : nil }

        func frame(_ time: Double, expecting ms: Double, line: UInt = #line) {
            window.frame(size, scale: 1, time: time)
            XCTAssertEqual(child.runtime.value(of: "ms")?.asDouble ?? -.infinity, ms, accuracy: 1e-8, line: line)
        }

        frame(0, expecting: 0)
        frame(0.1, expecting: 100)
        var timerFired = false
        let cancelTimer = child.clock.timer(.after, 0.09) { timerFired = true }
        defer { cancelTimer() }

        frame(0.15, expecting: 100)
        window.show(["shown": .bool(false)])
        frame(0.16, expecting: 100)
        child.show(["started": .bool(true)])
        window.show(["shown": .bool(true)])
        frame(0.17, expecting: 100)
        XCTAssertFalse(timerFired)
        XCTAssertEqual(child.runtime.value(of: "fresh")?.asDouble, 0)
        frame(0.2, expecting: 180)
        XCTAssertTrue(timerFired)
        XCTAssertEqual(child.runtime.value(of: "fresh")?.asDouble, 30)

        frame(0.24, expecting: 180)
        window.show(["shown": .bool(false)])
        frame(0.25, expecting: 180)
        window.show(["shown": .bool(true)])
        frame(0.27, expecting: 180)
        frame(0.3, expecting: 250)
        XCTAssertEqual(child.runtime.value(of: "fresh")?.asDouble, 100)
    }

    func testFrameSourceWakesTheWindowOnlyWhileItRuns() throws {
        let screen = try make("""
        import time
        state on = true
        state ms = 0 from time.frame(0, 0, on)
        Text("\\(ms)").fillWidth().fillHeight().onTap { on = !on }
        """)
        XCTAssertEqual(play(screen, [0, 0.1]), [0, 100])
        XCTAssertNotNil(screen.clock.next)
        screen.click(point)
        XCTAssertEqual(play(screen, [0.2, 0.3]), [200, 200])
        XCTAssertNil(screen.clock.next)
        screen.click(point)
        XCTAssertEqual(play(screen, [5, 5.1]), [200, 300])
    }

    func testSlowSubscribersDoNotCostEachOtherFrames() throws {
        let screen = try make("Text(\"\")")
        var uptime = 0.0, first: [Double] = [], second: [Double] = []
        screen.clock.uptime = { uptime }
        func subscribe(_ receive: @escaping (Double) -> Void) -> () -> Void {
            screen.loomFrames(maxFps: 60) { receive($0); uptime += 0.003 }
        }
        let stopFirst = subscribe { first.append($0) }
        let stopSecond = subscribe { second.append($0) }
        for frame in 1...60 {
            uptime = Double(frame) / 60
            screen.frame(size, scale: 1, time: uptime)
        }
        XCTAssertEqual(first.count, 60)
        XCTAssertEqual(second.count, 60)
        XCTAssertEqual(second.max() ?? 0, 1.0 / 60, accuracy: 1e-9)
        stopFirst()
        stopSecond()
        XCTAssertNil(screen.clock.next)
    }

    func testARunningFrameSourceDoesNotKeepAClosedScreen() throws {
        func playAndClose() throws -> () -> Screen? {
            let screen = try make("import time\nstate ms = 0 from time.frame()\nText(\"\\(ms)\")")
            XCTAssertEqual(play(screen, [0, 0.1]), [0, 100])
            return { [weak screen] in screen }
        }
        let closed = try playAndClose()
        XCTAssertNil(closed())
    }
}
