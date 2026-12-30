import CLoomHost
@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import LoomUI
import XCTest

final class PointerHoverTests: ScreenTestCase {
    private func shape(_ screen: Screen, _ p: CGPoint) -> UInt32? {
        time += 1
        screen.move(p, held: false)
        screen.frame(size, scale: 1, time: time)
        return (screen.shownCursor ?? nil) ?? CursorName.kind("")
    }

    func testSelectableTextShowsTheBeamInsideAViewWithAShape() throws {
        prepareDesktopText()
        let screen = try open("VStack(alignment: .leading, spacing: 0) { Text(\"Readable text\").selectable().frame(height: 20); Rect().frame(width: 200, height: 180) }.cursor(\"pointingHand\")")
        XCTAssertEqual(shape(screen, CGPoint(x: 10, y: 8)), UInt32(LOOM_CURSOR_I_BEAM))
        XCTAssertEqual(shape(screen, CGPoint(x: 10, y: 150)), UInt32(LOOM_CURSOR_POINTING_HAND))
    }

    func testAChartFollowsThePointerBelowALabel() throws {
        let screen = try open("""
        ZStack(alignment: .topLeading) {
            Chart(type: .line, series: [["id": "y", "name": "Joined", "color": "#34C759", "values": [1.0, 2.0, 3.0]]], x: [1704067200.0, 1704153600.0, 1704240000.0]).frame(width: 200, height: 200).id("chart")
            Text("Label").frame(width: 200, height: 100)
        }
        """)
        let chart = try element(screen, "chart")
        for y in [150.0, 50] {
            screen.move(CGPoint(x: 60, y: y), held: false)
            XCTAssertEqual(PointerLook(screen.painter, at: nil, tooltip: nil).chart, ObjectIdentifier(chart), "\(y)")
        }
        screen.exit()
        XCTAssertNil(PointerLook(screen.painter, at: nil, tooltip: nil).chart)
    }
}
