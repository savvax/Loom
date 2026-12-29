import XCTest
@testable import LoomUI

final class ModalInputTests: XCTestCase {
    private func response(_ code: UInt16, receives: Bool = true, dismisses: Bool = false, composing: Bool = false) -> ModalKeyResponse {
        ModalKeyResponse(code, receives: receives, dismissesOnAnyKey: dismisses, composing: composing)
    }

    func testOnlyEscapeStaysWithTheSheet() {
        XCTAssertEqual(response(53), .escape)
        XCTAssertEqual(response(36), .pass)
        XCTAssertEqual(response(53, composing: true), .pass)
        XCTAssertEqual(response(0, dismisses: true, composing: true), .dismiss)
        XCTAssertEqual(response(53, receives: false, dismisses: true), .pass)
        XCTAssertEqual([ModalKeyResponse.pass, .dismiss, .escape].map(\.consumesKey), [false, false, true])
    }

    func testCompositionIsAskedOnlyWhenTheKeyReachesTheSheet() {
        var asked: [String] = []
        func composing(_ value: Bool) -> Bool { asked.append("composing"); return value }
        _ = ModalKeyResponse(53, receives: false, dismissesOnAnyKey: false, composing: composing(false))
        _ = ModalKeyResponse(53, receives: true, dismissesOnAnyKey: true, composing: composing(false))
        XCTAssertEqual(asked, [])
        _ = ModalKeyResponse(53, receives: true, dismissesOnAnyKey: false, composing: composing(true))
        XCTAssertEqual(asked, ["composing"])
        XCTAssertEqual(ModalKeyResponse(53, receives: true, dismissesOnAnyKey: false, composing: composing(false)), .escape)
        XCTAssertEqual(asked, ["composing", "composing"])
    }

    func testPassivePreviewsReceiveOnlyEscape() {
        XCTAssertEqual([nil, 53, 36, 76, 48].map(LoomDocumentModal.Input.init(keyCode:)), [.press, .escape, .enter, .enter, .key])
        for input in [LoomDocumentModal.Input.press, .escape, .enter, .key] {
            XCTAssertTrue(input.reaches(passivePreview: false))
            XCTAssertEqual(input.reaches(passivePreview: true), input == .escape)
        }
    }

    func testEachInputRunsItsOwnHandlerAndOnlyInvokedConsumesIt() {
        var calls: [String] = []
        func handler(_ name: String, _ result: LoomDocumentModal.KeyResult = .invoked) -> () -> LoomDocumentModal.KeyResult {
            { calls.append(name); return result }
        }
        let handlers = LoomDocumentModal.Bindings(any: handler("any", .invokeNext), escape: handler("escape"), enter: handler("enter", .rejected),
                                pointer: handler("pointer"), closingPress: { calls.append("closing") })
        XCTAssertTrue(handlers.consumes(.press, composing: true))
        XCTAssertEqual(calls, ["closing", "pointer"])
        calls = []
        XCTAssertFalse(handlers.consumes(.key, composing: false))
        XCTAssertTrue(handlers.consumes(.escape, composing: false))
        XCTAssertFalse(handlers.consumes(.enter, composing: false))
        XCTAssertEqual(calls, ["any", "escape", "enter"])
        for input in [LoomDocumentModal.Input.escape, .enter, .key] { XCTAssertFalse(handlers.consumes(input, composing: true)) }
        XCTAssertEqual(calls.count, 3)
        for input in [LoomDocumentModal.Input.press, .escape, .enter, .key] { XCTAssertFalse(LoomDocumentModal.Bindings().consumes(input, composing: false)) }
    }

    func testAPressOutsideCountsOnlyWhenItStartsAndEndsOutside() {
        let bounds = CGRect(x: 0, y: 0, width: 100, height: 100), container = CGRect(x: 30, y: 30, width: 40, height: 40)
        let outside = CGPoint(x: 10, y: 10), inside = CGPoint(x: 50, y: 50), beyond = CGPoint(x: 120, y: 10)
        func closes(_ start: CGPoint, _ end: CGPoint, accepts: Bool = true) -> Bool {
            var press = ModalOutsidePress()
            press.begin(accepts, at: start, bounds: bounds, container: container)
            return press.end(at: end, bounds: bounds, container: container)
        }
        XCTAssertTrue(closes(outside, outside))
        XCTAssertFalse(closes(outside, inside))
        XCTAssertFalse(closes(inside, outside))
        XCTAssertFalse(closes(outside, beyond))
        XCTAssertFalse(closes(beyond, outside))
        XCTAssertFalse(closes(outside, outside, accepts: false))
        var press = ModalOutsidePress()
        press.begin(true, at: outside, bounds: bounds, container: container)
        XCTAssertFalse(press.end(at: inside, bounds: bounds, container: container))
        XCTAssertFalse(press.end(at: outside, bounds: bounds, container: container))
    }
}
