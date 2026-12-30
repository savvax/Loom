@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class PinchTests: ScreenTestCase {
    func testReplacingTheScreenCancelsAPinchAtItsLastPoint() throws {
        let screen = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"pinch\", magnification, ended, x, y, cancelled) }"), next = try make("Rect()")
        hold(Desktop.screen, screen) { Desktop.screen = $0 }
        screen.frame(size, scale: 1, time: 0)
        screen.pinch(CGPoint(x: 10, y: 20), by: 0, .began)
        Desktop.screen = screen
        screen.pinch(CGPoint(x: 30, y: 40), by: 0.5, .changed)
        Desktop.screen = next
        screen.pinch(CGPoint(x: 50, y: 60), by: 0, .ended)
        XCTAssertEqual(events, ["pinch 0 false 10 20 false", "pinch 0.5 false 30 40 false", "pinch 0 true 30 40 true"])
    }

    func testReplacingAPinchedChildCancelsOnlyTheDepartingScreen() throws {
        let window = try make("VStack(spacing: 0) { Rect().frame(width: 200, height: 50); Media(\"screen:child\").frame(width: 200, height: 150) }")
        var child = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"old\", magnification, ended, x, y, cancelled) }")
        let next = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"new\", ended, cancelled) }")
        window.embedded = { _ in child }
        window.frame(size, scale: 1, time: 0)
        window.pinch(CGPoint(x: 30, y: 60), by: 0, .began)
        window.frame(size, scale: 1, time: 1)
        window.pinch(CGPoint(x: 40, y: 80), by: 0.5, .changed)
        child = next
        window.frame(size, scale: 1, time: 2)
        window.pinch(CGPoint(x: 50, y: 90), by: 0, .ended)
        window.pinch(CGPoint(x: 50, y: 90), by: 0, .began)
        window.pinch(CGPoint(x: 50, y: 90), by: 0, .ended)
        XCTAssertEqual(events, ["old 0 false 30 10 false", "old 0.5 false 40 30 false", "old 0 true 40 30 true", "new false false", "new true false"])
    }

    func testADetachedDragCannotTakeTheNextPinch() throws {
        let window = try make("Media(\"screen:child\").frame(width: 200, height: 200)")
        let child = try make("Rect().fillWidth().fillHeight().onDrag { }.onMagnify { emit(\"old\", ended, cancelled) }")
        let next = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"new\", ended, cancelled) }")
        let p = CGPoint(x: 20, y: 50)
        window.embedded = { _ in child }
        window.frame(size, scale: 1, time: 0)
        window.down(p, button: 0, clicks: 1, modifiers: 0)
        window.move(CGPoint(x: 80, y: 90), held: true)
        window.pinch(p, by: 0, .began)
        window.embedded = { _ in next }
        window.frame(size, scale: 1, time: 1)
        window.pinch(p, by: 0, .began)
        window.pinch(p, by: 0, .ended)
        window.up(p, button: 0, clicks: 1, modifiers: 0)
        withExtendedLifetime(child) {}
        XCTAssertEqual(events, ["old false false", "old true true", "new false false", "new true false"])
    }

    func testFinishingAPinchCanDismissItsOwnScreen() throws {
        let screen = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"pinch\", ended, cancelled) }")
        hold(Desktop.screen, screen) { Desktop.screen = $0 }
        screen.emitted = { _, args in
            self.events.append(args.map(\.text).joined(separator: " "))
            if args.first == .bool(true) { Desktop.screen = nil }
            return true
        }
        screen.frame(size, scale: 1, time: 0)
        screen.pinch(CGPoint(x: 10, y: 20), by: 0, .began)
        screen.pinch(CGPoint(x: 30, y: 40), by: 0, .ended)
        XCTAssertEqual(events, ["false false", "true false"])
    }

    func testAPinchFollowsThePointerGestureAcrossEmbeddedScreenBoundaries() throws {
        let window = try make("""
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onPress { }.onMagnify { emit("parent", y, ended) }
            Media("screen:child").frame(width: 200, height: 100)
        }
        """)
        let child = try make("Rect().fillWidth().fillHeight().onDrag { }.onMagnify { emit(\"child\", y, ended) }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        let top = CGPoint(x: 20, y: 50), bottom = CGPoint(x: 20, y: 150)
        for (start, away) in [(top, bottom), (bottom, top)] {
            window.down(start, button: 0, clicks: 1, modifiers: 0)
            window.move(away, held: true)
            window.pinch(away, by: 0, .began)
            window.pinch(away, by: 0, .ended)
            window.up(away, button: 0, clicks: 1, modifiers: 0)
        }
        XCTAssertEqual(events, ["parent 150 false", "parent 150 true", "child -50 false", "child -50 true"])
    }

    func testADragWithoutMagnificationLeavesThePinchAtThePointer() throws {
        let window = try make("""
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onMagnify { emit("parent", ended) }
            Media("screen:child").frame(width: 200, height: 100)
        }
        """)
        let child = try make("Rect().fillWidth().fillHeight().onDrag { }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        let away = CGPoint(x: 20, y: 50)
        window.down(CGPoint(x: 20, y: 150), button: 0, clicks: 1, modifiers: 0)
        window.move(away, held: true)
        window.pinch(away, by: 0, .began)
        window.pinch(away, by: 0, .ended)
        window.up(away, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["parent false", "parent true"])
    }

    func testAPinchedViewWithAnAnimationFollowsTheFingers() throws {
        let screen = try make("""
        state zoom = 1
        ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 200, height: 200)
            .scale(zoom).animation(duration: 1, curve: "linear").onMagnify { zoom = zoom + magnification }
        """)
        var width: CGFloat?
        screen.draw { _, canvas, rect in
            width = canvas.t.bounds(rect).width
            return true
        }
        screen.frame(size, scale: 1, time: 0)
        screen.pinch(CGPoint(x: 100, y: 100), by: 0, .began)
        screen.pinch(CGPoint(x: 100, y: 100), by: 0.5, .changed)
        screen.frame(size, scale: 1, time: 0.1)
        XCTAssertEqual(try XCTUnwrap(width), 60, accuracy: 0.001)
    }

    func testAnEmbeddedScreenTakesThePinch() throws {
        let window = try make("VStack(spacing: 0) { Rect().frame(width: 200, height: 50); Media(\"screen:child\").frame(width: 200, height: 150) }")
        let child = try make("Rect().fillWidth().fillHeight().onMagnify { emit(\"child\", magnification, x, y) }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        window.pinch(CGPoint(x: 30, y: 60), by: 0, .began)
        window.pinch(CGPoint(x: 30, y: 60), by: 0.25, .changed)
        XCTAssertEqual(events, ["child 0 30 10", "child 0.25 30 10"])
    }

    func testAnEmbeddedScreenTakesTheTurnAndItsReplacementCancelsIt() throws {
        let window = try make("VStack(spacing: 0) { Rect().frame(width: 200, height: 50); Media(\"screen:child\").frame(width: 200, height: 150) }")
        let next = try make("Rect()")
        var child = try make("Rect().fillWidth().fillHeight().onRotate { emit(\"old\", degrees, x, y, cancelled) }")
        window.embedded = { _ in child }
        window.frame(size, scale: 1, time: 0)
        window.twist(CGPoint(x: 30, y: 60), by: 0, .began)
        window.frame(size, scale: 1, time: 1)
        window.twist(CGPoint(x: 40, y: 80), by: 6, .changed)
        child = next
        window.frame(size, scale: 1, time: 2)
        window.twist(CGPoint(x: 50, y: 90), by: 6, .changed)
        XCTAssertEqual(events, ["old 0 30 10 false", "old 6 40 30 false", "old 0 40 30 true"])
    }

    func testATurnFollowsTheDraggedViewAndReplacingTheScreenCancelsIt() throws {
        let screen = try make("""
        VStack(spacing: 0) {
            Rect().frame(width: 200, height: 100).onDrag { }.onRotate { emit("top", ended, cancelled) }
            Rect().frame(width: 200, height: 100).onRotate { emit("bottom") }
        }
        """), next = try make("Rect()")
        hold(Desktop.screen, screen) { Desktop.screen = $0 }
        screen.frame(size, scale: 1, time: 0)
        let away = CGPoint(x: 20, y: 150)
        screen.down(CGPoint(x: 20, y: 50), button: 0, clicks: 1, modifiers: 0)
        screen.move(away, held: true)
        screen.twist(away, by: 0, .began)
        Desktop.screen = next
        screen.twist(away, by: 1, .changed)
        XCTAssertEqual(events, ["top false false", "top true true"])
    }
}
