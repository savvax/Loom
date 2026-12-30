import Foundation
import LoomCore
import XCTest
@testable import LoomDesktop
@testable import LoomRenderer

final class ShakeTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 400, height: 200) }
    private var beeps = 0

    override func setUp() {
        super.setUp()
        beeps = 0
        hold(Screen.beep, { [weak self] in self?.beeps += 1 }) { Screen.beep = $0 }
    }

    private func open(_ source: String) throws -> Screen {
        let folder = try temporaryFolder()
        let library = #"""
        [{"name":"ui","summary":"","functions":[{"name":"shake","summary":"","kind":"action","access":"user","parameters":["id","silent"],"parameterTypes":["string","bool"],"optional":1},{"name":"shakeWhole","summary":"","kind":"action","access":"user","parameters":["id"],"parameterTypes":["string"],"optional":0}]}]
        """#
        for (name, text) in ["screen.loom": "import ui\n" + source, "prelude.loom": "", "TelegramLibraries.json": library] {
            try Data(text.utf8).write(to: folder.appendingPathComponent(name))
        }
        let screen = try Screen(Options([folder.appendingPathComponent("screen.loom").path, "--prelude", folder.appendingPathComponent("prelude.loom").path]))
        screen.frame(size, scale: 1, time: 0)
        return screen
    }

    private func tap(_ id: String, in screen: Screen, at time: Double) throws {
        let e = try XCTUnwrap(screen.element(withId: id)), frame = screen.absoluteFrame(e), p = CGPoint(x: frame.midX, y: frame.midY)
        screen.click(p)
        screen.frame(size, scale: 1, time: time)
    }

    func testShakeOfAMissingViewOnlyBeeps() throws {
        let screen = try open("""
        VStack { Rect().fill(.card).frame(width: 40, height: 40).id("wrong").onTap { ui.shake("missing"); ui.shake("other", true) } }
        """)
        try tap("wrong", in: screen, at: 1)
        XCTAssertEqual(beeps, 1)
        XCTAssertTrue(screen.painter.shakes.isEmpty)
    }

    func testShakesBeepOnceUnlessTheyAreSilent() throws {
        for (call, expected) in [
            ("ui.shake(\"box\", false)", 1), ("ui.shake(\"box\", true)", 0), ("ui.shake(\"row\", true)", 0), ("ui.shake(\"auth.password\", true)", 0), ("ui.shake(\"code\", true)", 0),
            ("ui.shakeWhole(\"card\")", 1), ("ui.shakeWhole(\"code\")", 1), ("ui.shakeWhole(\"shortcut\")", 1), ("ui.shakeWhole(\"missing\")", 1)
        ] {
            beeps = 0
            let screen = try open("""
            state code = "12"
            VStack(spacing: 0) {
                Rect().fill(.card).frame(width: 40, height: 20).id("go").onTap { \(call) }
                Rect().fill(.accent).frame(width: 40, height: 20).id("box")
                HStack { TextField("Name").id("inner") }.id("row")
                TextField("Password").secretField("auth.password").id("secret")
                HStack { TextField("Password").secretField("card").id("field") }.id("card")
                CodeField(count: 4, code: $code).id("code")
                KeyEntry(text: "", selection: [0, 0]).id("shortcut")
            }
            """)
            try tap("go", in: screen, at: 1)
            XCTAssertEqual(beeps, expected, call)
        }
    }

    func testAWrongKeyOfACodeBeepsAndReturnDoesNot() throws {
        let screen = try open("""
        state code = "12"
        VStack { CodeField(count: 4, code: $code).id("code").onTap { code = "" } }
        """)
        XCTAssertTrue(screen.focus(on: "code"))
        screen.key("left", modifiers: 0)
        screen.edit(0, session: try XCTUnwrap(screen.painter.field).session, range: nil, text: "x", selected: nil)
        XCTAssertEqual(beeps, 1)
        screen.key("enter", modifiers: 0)
        XCTAssertEqual(beeps, 1)
    }

    func testTheTextOfARejectedFieldGivesWayToTheNextTry() throws {
        let screen = try open("""
        VStack(spacing: 0) {
            TextField("New").secretField("new")
            TextField("Again").secretField("again")
            TextField("Closed").secretField("closed").disabled(true)
            TextField("Name").id("name")
        }
        """)
        func shake(_ ids: String..., silent: Bool = false) -> Range<Int>? {
            for id in ids { screen.wantShake(id, whole: false, silent: silent) }
            screen.frame(size, scale: 1, time: 1)
            return screen.fieldSelection
        }
        ["new", "again", "name"].forEach { screen.setText($0, "9999") }
        XCTAssertNil(shake("new", silent: true))
        XCTAssertNil(shake("name"))
        for (first, last) in [("new", "again"), ("again", "new")] {
            let selection = shake(first, last)
            XCTAssertEqual(screen.painter.field?.element?.style.secretField, last)
            XCTAssertEqual(selection, 0..<4)
        }
        XCTAssertTrue(screen.focus(on: "name"))
        XCTAssertEqual(shake("name", silent: true), 4..<4)
        XCTAssertEqual(shake("closed", "name"), 0..<4)
        beeps = 0
        XCTAssertEqual(shake("name", "name"), 0..<4)
        XCTAssertEqual(beeps, 1)
    }
}
