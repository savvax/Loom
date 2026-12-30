import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class ElementShakeTests: LoomUITestCase {
    static let behaviour = [
        "ui.shake(id) on an element without a text field shakes its layer and beeps once: testShakeWithoutSilentBeeps",
        "ui.shake(id, true) on such an element shakes its layer without a beep: testSilentShakeDoesNotBeep",
        "a silent shake of an id that is not on screen stays quiet: testSilentShakeOfAMissingIdDoesNotBeep",
    ]

    func make() throws -> LoomView {
        let doc = try LoomCompiler.compile("""
        VStack(spacing: 0) { Text("Install").padding(8).background(.accent).id("install-update") }.padding(20)
        """)
        let view = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), frame: NSRect(x: 0, y: 0, width: 300, height: 100), trust: .app)
        return shown(view)
    }

    func shaken(_ view: LoomView) throws -> [Bool] {
        try XCTUnwrap(view.rustPage).layers(id: "install-update").map { $0.animation(forKey: "position") != nil }
    }

    func countingBeeps(_ body: () throws -> Void) rethrows -> Int {
        let saved = LoomView.beep
        var beeps = 0
        LoomView.beep = { beeps += 1 }
        defer { LoomView.beep = saved }
        try body()
        return beeps
    }

    func testShakeWithoutSilentBeeps() throws {
        let view = try make()
        let beeps = try countingBeeps {
            view.shake(id: "install-update", silent: false)
            XCTAssertEqual(try shaken(view), [true, true])
        }
        XCTAssertEqual(beeps, 1)
    }

    func testSilentShakeDoesNotBeep() throws {
        let view = try make()
        let beeps = try countingBeeps {
            view.shake(id: "install-update", silent: true)
            XCTAssertEqual(try shaken(view), [true, true])
        }
        XCTAssertEqual(beeps, 0)
    }

    func testSilentShakeOfAMissingIdDoesNotBeep() throws {
        let view = try make()
        let beeps = countingBeeps {
            view.shake(id: "missing", silent: true)
            view.shake(id: "missing", silent: false)
        }
        XCTAssertEqual(beeps, 1)
    }
}
