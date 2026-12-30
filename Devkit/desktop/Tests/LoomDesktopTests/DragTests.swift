@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class DragTests: ScreenTestCase {
    private func drag(_ screen: Screen, _ points: CGPoint..., modifiers: UInt32 = 0) -> [String] {
        events = []
        screen.down(points[0], button: 0, clicks: 1, modifiers: modifiers)
        for p in points.dropFirst() { screen.move(p, held: true, modifiers: modifiers) }
        screen.up(points[points.count - 1], button: 0, clicks: 1, modifiers: modifiers)
        return events
    }

    func testADragAndAPressFollowTheKeyOfTheirRow() throws {
        func items(_ keys: Range<Int>, _ version: Int) -> [String: Value] { ["items": .list(keys.map { .record(["id": .int($0), "version": .int(version)]) })] }
        let press = CGPoint(x: 100, y: 20), next = CGPoint(x: 120, y: 20), end = CGPoint(x: 140, y: 20)
        for (keys, version) in [(0..<200, 1), (100..<200, 0)] {
            let screen = try open("""
            state items = map(range(0, 200), i => ["id": i, "version": 0])
            ScrollView { List(spacing: 0) { for item in items key item.id { VStack { Rect().frame(width: 200, height: 40)
                .onPress { emit("press", item.id, item.version, pressed) }.onDrag { emit("drag", item.id, item.version, dx, ended) }.onMagnify { emit("pinch", item.id, item.version) } } } } }
            """)
            events = []
            screen.down(press, button: 0, clicks: 1, modifiers: 0)
            screen.move(next, held: true)
            for state in [items(0..<0, 0), items(keys, 1)] {
                screen.show(state)
                screen.frame(size, scale: 1, time: 0)
            }
            screen.pinch(next, by: 0, .began)
            screen.move(end, held: true)
            screen.up(end, button: 0, clicks: 1, modifiers: 0)
            XCTAssertEqual(events, ["press 0 0 true", "drag 0 0 20 false", "pinch 0 \(version)", "drag 0 \(version) 40 false", "press 0 \(version) false", "drag 0 \(version) 40 true"])
        }
    }

    func testADragEndsInItsFirstViewWhenTheWholeListIsGone() throws {
        let screen = try open("""
        state shown = true
        state items = [["id": 0, "version": 0]]
        VStack { if shown { List(spacing: 0) { for item in items key item.id {
            Rect().frame(width: 200, height: 40).onDrag { emit("drag", item.version, ended) }
        } } } }
        """)
        events = []
        screen.down(CGPoint(x: 100, y: 100), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 120, y: 100), held: true)
        let changed = Value.list([.record(["id": .int(0), "version": .int(1)])])
        for items in [Value.list([]), changed] {
            screen.show(["items": items])
            screen.frame(size, scale: 1, time: 0)
        }
        screen.move(CGPoint(x: 130, y: 100), held: true)
        screen.show(["shown": .bool(false)])
        screen.frame(size, scale: 1, time: 0)
        screen.up(CGPoint(x: 130, y: 100), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["drag 0 false", "drag 1 false", "drag 0 true"])
    }

    func testARecreatedRowIsKeptWhenTheListScrolls() throws {
        let screen = try open("""
        state items = map(range(0, 200), i => ["id": i, "version": 0])
        ScrollView { List(spacing: 0) { for item in items key item.id { Rect().frame(width: 200, height: 40)
            .onPress { emit("press", item.id, item.version, pressed) }.onDrag { emit("drag", item.id, item.version, ended) } } } }
        """)
        let start = CGPoint(x: 100, y: 20), next = CGPoint(x: 120, y: 20)
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(next, held: true)
        for items in [[], (0..<200).map { Value.record(["id": .int($0), "version": .int(1)]) }] {
            screen.show(["items": .list(items)])
            screen.frame(size, scale: 1, time: 0)
        }
        events = []
        screen.scroll(next, dx: 0, dy: -4000, precise: true)
        screen.frame(size, scale: 1, time: 1)
        screen.up(next, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["press 0 1 false", "drag 0 1 true"])
    }

    func testAnEmbeddedScreenTakesTheDrag() throws {
        let window = try open("VStack(spacing: 0) { Rect().frame(width: 200, height: 50); Media(\"screen:child\").frame(width: 200, height: 150) }")
        let child = try open("Rect().fillWidth().fillHeight().onTap { emit(\"tap\") }.onDrag { emit(\"child\", dx, dy, x, y, ended) }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        XCTAssertEqual(drag(window, CGPoint(x: 30, y: 60), CGPoint(x: 30, y: 20)), ["child 0 -40 30 10 false", "child 0 -40 30 10 true"])
    }

    func testAHandleAboveAnEmbeddedScreenTakesTheDrag() throws {
        let window = try open("ZStack(alignment: .topLeading) { Media(\"screen:child\").frame(width: 200, height: 200); Rect().frame(width: 8, height: 200).onDrag { emit(\"resize\", dx, ended) }; Rect().frame(width: 8, height: 200).margin(leading: 100).onDrag { emit(\"off\") }.disabled() }")
        let child = try open("Rect().fillWidth().fillHeight().onTap { emit(\"tap\") }")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        XCTAssertEqual(drag(window, CGPoint(x: 4, y: 100), CGPoint(x: 60, y: 100)), ["resize 56 false", "resize 56 true"])
        XCTAssertEqual(drag(window, CGPoint(x: 104, y: 100)), ["tap"])
    }

    func testADraggedViewWithAnAnimationStaysUnderThePointer() throws {
        let screen = try open("""
        state pos = 0
        ZStack(alignment: .topLeading) {
            ZStack { Image("face").frame(width: 40, height: 40) }.frame(width: 40, height: 40)
                .offset(x: pos).animation(duration: 1, curve: "linear").onDrag { pos = ended ? 0 : dx }
        }.fillWidth().fillHeight()
        """)
        var left: CGFloat?
        screen.draw { _, canvas, rect in
            left = canvas.t.bounds(rect).minX
            return true
        }
        func shown(_ time: Double) throws -> CGFloat {
            screen.frame(size, scale: 1, time: time)
            return try XCTUnwrap(left)
        }
        screen.down(CGPoint(x: 20, y: 20), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 80, y: 20), held: true)
        XCTAssertEqual(try shown(0.1), 60, accuracy: 0.001)
        screen.up(CGPoint(x: 80, y: 20), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(try shown(0.2), 60, accuracy: 0.001)
        XCTAssertEqual(try shown(0.7), 30, accuracy: 0.001)
        screen.down(CGPoint(x: 20, y: 20), button: 0, clicks: 1, modifiers: 0)
        screen.move(CGPoint(x: 40, y: 20), held: true)
        XCTAssertEqual(try shown(0.8), 20, accuracy: 0.001)
    }

    func testADragThatLostItsReleaseEndsAtTheNextPress() throws {
        let screen = try open("""
        Rect().frame(width: 200, height: 200).onDrag { emit("drag", dx, ended, began) }
        """)
        let start = CGPoint(x: 100, y: 100), next = CGPoint(x: 120, y: 100)
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(next, held: true)
        screen.move(start, held: false)
        XCTAssertEqual(drag(screen, start, next), ["drag 20 true false", "drag 20 false true", "drag 20 true false"])
    }
}
