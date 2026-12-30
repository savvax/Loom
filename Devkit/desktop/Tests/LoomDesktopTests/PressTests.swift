@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class PressTests: DesktopTextTestCase {
    func testARightClickHonoursYieldsToControls() throws {
        let size = CGSize(width: 200, height: 200)
        let screen = try open("""
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 200, height: 200).onMenu { emit("menu") }.yieldsToControls()
            Rect().frame(width: 60, height: 60).onTap { emit("tap") }
        }
        """, size: size)
        screen.down(CGPoint(x: 30, y: 30), button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, [])
        screen.down(CGPoint(x: 100, y: 100), button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["menu"])

        prepareDesktopText()
        let nested = try open("""
        state text = "hello"
        VStack(alignment: .leading, spacing: 0) {
            ZStack(alignment: .topLeading) {
                VStack(alignment: .leading) {
                    Text("Copyable").selectable().frame(width: 200, height: 100)
                }.frame(width: 200, height: 100).onMenu { emit("rowMenu") }.yieldsToControls()
                Rect().frame(width: 80, height: 40).onTap { emit("tap") }
            }.frame(width: 200, height: 100)
            TextField(text: $text).frame(width: 120, height: 40).yieldsToControls()
            Spacer()
        }.frame(width: 200, height: 200)
        """, size: size)
        nested.down(CGPoint(x: 20, y: 20), button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, [])
        nested.down(CGPoint(x: 150, y: 20), button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["rowMenu"])
        nested.down(CGPoint(x: 20, y: 120), button: 1, clicks: 1, modifiers: 0)
        XCTAssertNotNil(nested.openMenu)
    }

    func testADisabledRowRunsOnlyItsTap() throws {
        let size = CGSize(width: 100, height: 100), point = CGPoint(x: 50, y: 50)
        let screen = try open("""
        VStack {
            HStack { Text("Details") }.frame(width: 100, height: 100).disabled(true)
                .onTap { emit("explain") }.onPress { emit("press") }.onMenu { emit("menu") }
                .onDoubleTap { emit("double") }.onLongPress { emit("hold") }
        }.onMenu { emit("outer") }
        """, size: size, held: true)
        screen.click(point, clicks: 2)
        XCTAssertEqual(take(), ["explain"])
        screen.down(point, button: 0, clicks: 1, modifiers: 0)
        screen.frame(size, scale: 1, time: 1)
        screen.up(point, button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(take(), ["explain"])
        XCTAssertEqual(screen.holdDelay(point), 0.5)
        screen.hold(point)
        screen.click(point, button: 1)
        XCTAssertEqual(events, ["outer", "outer"])
        XCTAssertFalse(screen.accessNodes().contains { $0.allowed.contains(.menu) })
    }

    func testEmbeddedFilterPreservesTheOuterField() throws {
        let size = CGSize(width: 200, height: 80)
        let window = try Screen(document: LoomCompiler.compile("""
        VStack(spacing: 0) {
            TextField("Search").fillWidth().frame(height: 40)
            Media("screen:filters").fillWidth().frame(height: 40)
        }
        """), title: "", size: size, state: [:])
        let filters = try Screen(document: LoomCompiler.compile("Rect().fillWidth().fillHeight().takesFocus(false).onTap { emit(\"filter\") }"), title: "", size: size, state: [:])
        var taps = 0
        filters.hear { _, _ in taps += 1 }
        window.embedded = { $0 == "screen:filters" ? filters : nil }
        window.frame(size, scale: 1, time: 0)
        for y in [20, 60] {
            window.click(CGPoint(x: 100, y: y))
        }
        XCTAssertEqual(taps, 1)
        XCTAssertTrue(window.editing)
    }

    func testShiftClickDoesNotFollowALinkInAnotherParagraph() throws {
        let link = CGPoint(x: 10, y: 60)
        let screen = try open("""
        VStack(spacing: 0) {
            Text("Article").selectable().frame(width: 100, height: 40)
            Text("[Terms](terms)").markdown().selectable().frame(width: 100, height: 40).onLink { emit("link", url) }
        }
        """, size: CGSize(width: 100, height: 80))
        screen.click(CGPoint(x: 10, y: 20), clicks: 2)
        XCTAssertEqual(screen.selectedText, "Article")
        screen.click(link, modifiers: 1)
        XCTAssertEqual(screen.selectedText, "Article")
        XCTAssertTrue(events.isEmpty)
        screen.click(link)
        XCTAssertNil(screen.selectedText)
        XCTAssertEqual(events, ["link terms"])
    }

    func testSelectingOrRevealingTextPressesTheViewAroundIt() throws {
        let size = CGSize(width: 200, height: 60), point = CGPoint(x: 100, y: 30)
        for (text, clicks, selected, expected) in [
            ("Text(\"MMMM\").selectable()", 2, "MMMM", ["press true", "press false"]),
            ("Text { Span(\"MMMM\").spoiler() }", 1, nil, ["press true", "press false", "text reveal"]),
        ] {
            let screen = try open("""
            VStack { \(text).font(size: 40).frame(width: 200, height: 60).textAlign(.center) }
                .onPress { emit("press", pressed) }.onTextAction { emit("text", phase) }
            """, size: size)
            screen.click(point, clicks: clicks)
            XCTAssertEqual(events, expected, text)
            XCTAssertEqual(screen.selectedText, selected)
        }
    }
}
