import XCTest
@testable import LoomCore

final class ModalContainerLayoutTests: XCTestCase {
    func testTheBorderIsDrawnAroundTheContent() {
        XCTAssertEqual(ModalContainerLayout.contentSize(CGSize(width: -5, height: 80)), CGSize(width: 2, height: 80))
        XCTAssertEqual(ModalContainerLayout.contentSize(CGSize(width: 90, height: 1.5)), CGSize(width: 90, height: 2))
        let content = CGSize(width: 300, height: 200)
        XCTAssertEqual(ModalContainerLayout.containerSize(content, bordered: false), content)
        XCTAssertEqual(ModalContainerLayout.containerSize(content, bordered: true), CGSize(width: 302, height: 202))
        for bordered in [false, true] {
            let container = CGRect(origin: CGPoint(x: 40, y: 30), size: ModalContainerLayout.containerSize(content, bordered: bordered))
            let layout = ModalContainerLayout(container: container, bordered: bordered)
            XCTAssertEqual(layout.container, container)
            XCTAssertEqual(layout.clip, CGRect(origin: bordered ? CGPoint(x: 1, y: 1) : .zero, size: content))
            XCTAssertEqual(layout.content, CGRect(origin: .zero, size: content))
        }
    }

    func testCentringRoundsToWholePointsAndMayStartOutsideTheWindow() {
        let window = CGSize(width: 501, height: 340)
        XCTAssertEqual(ModalContainerLayout.centered(CGSize(width: 120, height: 61), in: window), CGRect(x: 191, y: 140, width: 120, height: 61))
        XCTAssertEqual(ModalContainerLayout.centered(CGSize(width: 520, height: 341), in: window), CGRect(x: -10, y: -1, width: 520, height: 341))
    }
}
