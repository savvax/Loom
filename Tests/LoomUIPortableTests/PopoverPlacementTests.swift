import LoomCompiler
import LoomCore
import LoomLayoutPlans
@testable import LoomUI
import XCTest

final class PopoverPlacementTests: XCTestCase {
    private let window = CGSize(width: 320, height: 240)

    private func place(_ size: CGSize, at anchor: CGRect, _ edge: String, gap: Double = 8) -> CGRect {
        LoomLayoutPlan(document: LoomPlans.floating).evaluate("popover", [
            .double(window.width), .double(window.height), .double(size.width), .double(size.height),
            .double(anchor.minX), .double(anchor.minY), .double(anchor.width), .double(anchor.height), .string(edge), .double(gap),
        ]).frame("body")
    }

    func testThePopoverFlipsToTheSideWithRoomAndStaysInTheWindow() {
        let size = CGSize(width: 112, height: 80)
        XCTAssertEqual(place(size, at: CGRect(x: 10, y: 200, width: 20, height: 20), "below"), CGRect(x: 0, y: 112, width: 112, height: 80))
        XCTAssertEqual(place(size, at: CGRect(x: 150, y: 10, width: 20, height: 20), "above"), CGRect(x: 104, y: 38, width: 112, height: 80))
        XCTAssertEqual(place(size, at: CGRect(x: 150, y: 100, width: 20, height: 20), "right"), CGRect(x: 178, y: 70, width: 112, height: 80))
    }

    func testWithoutAGapThePopoverTouchesItsAnchor() {
        XCTAssertEqual(place(CGSize(width: 500, height: 200), at: CGRect(x: 0, y: 0, width: 20, height: 20), "left", gap: 0), CGRect(x: 20, y: 0, width: 300, height: 200))
    }

    func testNoRoomBesideTheAnchorLeavesNoHeight() {
        XCTAssertLessThan(place(CGSize(width: 112, height: 80), at: CGRect(x: 0, y: 5, width: 320, height: 230), "below").height, 2)
    }

    func testOnlyThePartInsideEveryClippingParentCounts() throws {
        let view = LoomView(document: try LoomCompiler.compile("""
        state targetHidden = false
        state scrollHidden = false
        state clipWidth = 50
        ZStack(alignment: .topLeading) {
            ScrollView {
                Group {
                    if true {
                        ZStack(alignment: .topLeading) {
                            Rect().frame(width: 60, height: 60).offset(x: 10, y: 10).hidden(targetHidden).id("target")
                        }.frame(width: clipWidth, height: 90).clip().offset(x: -20)
                    }
                }
            }.frame(width: 90, height: 40).offset(x: 20).hidden(scrollHidden)
        }.fillWidth().fillHeight()
        """), trust: .app)
        func anchor(_ width: Int = 200, _ height: Int = 200) -> CGRect? {
            view.frame = CGRect(x: 0, y: 0, width: width, height: height)
            view.updateNow()
            return view.visiblePopoverAnchor("target")
        }
        XCTAssertEqual(anchor(), CGRect(x: 20, y: 10, width: 30, height: 30))
        XCTAssertEqual(anchor(25, 15), CGRect(x: 20, y: 10, width: 5, height: 5))
        view.set("clipWidth", .int(20))
        XCTAssertNil(anchor())
        view.set("clipWidth", .int(50))
        for state in ["targetHidden", "scrollHidden"] {
            view.set(state, .bool(true))
            XCTAssertNil(anchor(), state)
            view.set(state, .bool(false))
            XCTAssertNotNil(anchor(), state)
        }
    }
}
