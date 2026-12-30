@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import XCTest

final class PressRuleTests: ScreenTestCase {
    override var holdsClock: Bool { true }
    private let start = CGPoint(x: 100, y: 100)

    private func press(_ screen: Screen, _ points: CGPoint..., clicks: Int = 1) -> [String] {
        events = []
        screen.down(points[0], button: 0, clicks: clicks, modifiers: 0)
        for p in points.dropFirst() { screen.move(p, held: true) }
        screen.up(points[points.count - 1], button: 0, clicks: clicks, modifiers: 0)
        return events
    }

    func testAPressIsForgottenOnceItEnds() throws {
        let screen = try open("Rect().frame(width: 200, height: 200).onTap { emit(\"tap\") }.onDoubleTap { emit(\"double\") }")
        let far = CGPoint(x: 120, y: 100)
        XCTAssertEqual(press(screen, start, far), [])
        XCTAssertNil(screen.pointerPress)
        #if os(macOS)
        screen.click(start, clicks: 2, modifiers: 2)
        XCTAssertEqual(events, ["double"])
        #endif
        screen.down(start, button: 0, clicks: 1, modifiers: 0)
        screen.move(far, held: true)
        XCTAssertEqual(screen.pointerPress?.isDrag, true)
        screen.move(far, held: false)
        XCTAssertNil(screen.pointerPress)
    }

    func testScreenPressHoldScrollYieldAndTextSelectionReleaseParity() throws {
        prepareDesktopText()
        let scroll = try open("ZStack(alignment: .topLeading) { Rect().frame(width: 200, height: 200).onScroll { emit(\"s\") }.yieldsToControls(); ScrollView { Rect().frame(width: 60, height: 400) }.frame(width: 60, height: 60) }")
        XCTAssertNil(scroll.scrollAction(at: CGPoint(x: 30, y: 30), dx: 0, dy: 5, precise: false))
        XCTAssertNotNil(scroll.scrollAction(at: CGPoint(x: 150, y: 150), dx: 0, dy: 5, precise: false))
        XCTAssertEqual(events, ["s"])
        let seg = try open("VStack { Segments(titles: [\"A\", \"B\"], selected: 0).frame(width: 200, height: 40).onLongPress { emit(\"hold\") } }.onMenu { emit(\"menu\") }")
        seg.down(CGPoint(x: 50, y: 20), button: 0, clicks: 1, modifiers: 0)
        seg.frame(size, scale: 1, time: 1)
        seg.up(CGPoint(x: 50, y: 20), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, [])
        seg.hold(CGPoint(x: 50, y: 20))
        XCTAssertEqual(events, ["menu"])
        let flip = try open("state early = true\nRect().frame(width: 200, height: 200).tapOnPress(early).onTap { early = false; emit(\"tap\") }")
        XCTAssertEqual(press(flip, start), ["tap"])
        let sel = try open("VStack { Text(\"Readable text\").font(size: 30).selectable().frame(width: 200, height: 100) }.onPress { emit(\"p\", pressed) }")
        sel.down(CGPoint(x: 40, y: 40), button: 0, clicks: 1, modifiers: 0)
        sel.move(CGPoint(x: 120, y: 40), held: true)
        XCTAssertEqual(events, ["p true"])
        sel.up(CGPoint(x: 120, y: 40), button: 0, clicks: 1, modifiers: 0)
        XCTAssertEqual(events, ["p true", "p false"])
    }
}
