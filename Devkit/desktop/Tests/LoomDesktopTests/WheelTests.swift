@testable import LoomDesktop
@testable import LoomRenderer
import LoomCore
import XCTest

final class WheelTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 100, height: 100) }
    private let point = CGPoint(x: 25, y: 50)
    private let list = "ScrollView { Rect().frame(width: 100, height: 400) }.frame(width: 100, height: 100)"

    private func wheel(_ screen: Screen, dx: Double = 0, precise: Bool = true) -> [[String]] {
        var events: [[String]] = []
        screen.emitted = { events.append([$0] + $1.map(\.text)); return true }
        screen.frame(size, scale: 1, time: 0)
        screen.scroll(point, dx: dx, dy: -20, precise: precise)
        return events
    }

    private func isScrolled(_ screen: Screen) throws -> Bool {
        try XCTUnwrap(screen.hit(point) { $0.kind == .scroll }).element.scrollOffset.y > 0
    }

    func testAnEmbeddedScreenGetsTheWheelOnlyWhereNothingAboveTakesIt() throws {
        let media = "Media(\"screen:child\").frame(width: 100, height: 100)", cover = "Rect().frame(width: 100, height: 100)"
        let cases: [(source: String, events: [[String]], reaches: Bool)] = [
            ("ZStack { \(media)\n\(cover) }", [], true),
            ("ZStack { \(media)\n\(cover).onScroll { emit(\"wheel\") } }", [["wheel"]], false),
            ("ZStack { \(media)\n\(cover).swallowsScroll() }", [], false),
            ("ZStack { \(media) }.onScroll { emit(\"wheel\") }", [], true),
            ("ZStack { \(media) }.swallowsScroll()", [], true),
            ("ZStack { \(media)\n\(cover) }.swallowsScroll()", [], true),
            ("ZStack(alignment: .topLeading) { \(media)\nZStack { \(cover) }.frame(width: 10, height: 10).swallowsScroll() }", [], false),
            ("ZStack { \(media)\n\(list) }", [], false),
            ("ZStack { \(media)\nScrollView { \(cover) }.frame(width: 100, height: 100) }", [], true),
            ("ScrollView { \(media)\nRect().frame(width: 100, height: 400) }.frame(width: 100, height: 100)", [], true),
        ]
        for (source, events, reaches) in cases {
            let window = try make(source), child = try make(list)
            window.embedded = { $0 == "screen:child" ? child : nil }
            XCTAssertEqual(wheel(window), events, source)
            XCTAssertEqual(try isScrolled(child), reaches, source)
        }
    }

    func testAScrollViewDrawnOverAnEmbeddedScreenScrolls() throws {
        let strip = "ScrollView(.horizontal) { Rect().frame(width: 400, height: 100) }.frame(width: 100, height: 100)"
        for (above, kind) in [(list, NodeKind.scroll), (strip, .hscroll)] {
            let window = try make("ZStack { Media(\"screen:child\").frame(width: 100, height: 100)\n\(above) }"), child = try make(list)
            window.embedded = { $0 == "screen:child" ? child : nil }
            window.frame(size, scale: 1, time: 0)
            XCTAssertTrue(window.scroll(point, dx: 0, dy: -20, precise: false))
            let offset = try XCTUnwrap(window.hit(point) { $0.kind == kind }).element.scrollOffset
            XCTAssertEqual(offset, kind == .scroll ? CGPoint(x: 0, y: 20) : CGPoint(x: 20, y: 0), above)
            XCTAssertFalse(try isScrolled(child), above)
        }
    }

    func testSwallowsScrollStopsTheWheelAnEmbeddedScreenDoesNotUse() throws {
        let window = try make("ZStack { \(list)\nZStack { Media(\"screen:child\").frame(width: 100, height: 100) }.swallowsScroll() }")
        let child = try make("Rect().frame(width: 100, height: 100)")
        window.embedded = { $0 == "screen:child" ? child : nil }
        XCTAssertEqual(wheel(window), [])
        XCTAssertFalse(try isScrolled(window))
    }

    func testAnEmbeddedDocumentReceivesTheHeldKeys() throws {
        let window = try make("Media(\"screen:child\").frame(width: 100, height: 100)")
        let child = try make("Rect().frame(width: 100, height: 100).onScroll { emit(\"wheel\", join(modifiers, \"+\")) }")
        var events: [[String]] = []
        child.emitted = { events.append($1.map(\.text)); return true }
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        window.scroll(point, dx: 0, dy: -40, precise: false, modifiers: 2)
        window.scroll(point, dx: 0, dy: -40, precise: false)
        XCTAssertEqual(events, [["ctrl"], [""]])
    }
}
