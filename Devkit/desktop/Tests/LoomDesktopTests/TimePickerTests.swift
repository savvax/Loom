@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class TimePickerTests: XCTestCase {
    private let size = CGSize(width: 200, height: 60)

    private func singlePicker() throws -> Screen {
        try Screen(document: LoomCompiler.compile("TimePicker(time: [\"hours\": 9, \"minutes\": 5]).frame(width: 200, height: 40)"), title: "", size: size, state: [:])
    }

    private func draw(_ screen: Screen) { screen.frame(size, scale: 1, time: 0) }

    private func picker(_ screen: Screen) throws -> Element { try XCTUnwrap(screen.hit(CGPoint(x: 119, y: 29)) { $0.kind == .timePicker }?.element) }

    private func layout(_ screen: Screen) throws -> TimeLayout { try TimeLayout(picker(screen), typesetter()) }

    func testTabWrapsFromMinutesToHoursWhenThePickerIsTheOnlyStop() throws {
        let screen = try singlePicker()
        draw(screen)
        screen.focusControl(try picker(screen))
        screen.key("tab", modifiers: 0)
        XCTAssertEqual(screen.painter.timeEntry?.index, 1)
        screen.key("tab", modifiers: 0)
        XCTAssertEqual(screen.painter.timeEntry?.index, 0)
    }

    func testAPickerThatTakesNoFocusLeavesTheKeyboardToTheOuterField() throws {
        let size = CGSize(width: 200, height: 80)
        for (modifier, kept) in [(".takesFocus(false)", true), ("", false)] {
            let window = try Screen(document: LoomCompiler.compile("""
            VStack(spacing: 0) {
                TextField("Search").fillWidth().frame(height: 40).id("search")
                Media("screen:child").fillWidth().frame(height: 40)\(modifier)
            }
            """), title: "", size: size, state: [:])
            let child = try singlePicker()
            window.embedded = { $0 == "screen:child" ? child : nil }
            window.frame(size, scale: 1, time: 0)
            let hours = try layout(child).fields[0].frame
            for point in [CGPoint(x: 100, y: 20), CGPoint(x: hours.midX, y: hours.midY + 40)] {
                window.click(point)
            }
            XCTAssertEqual(child.editing, !kept, modifier)
            window.type("7")
            XCTAssertEqual(window.text("search"), kept ? "7" : "", modifier)
        }
    }

    func testAPickerInAnEmbeddedScreenGetsTheKeys() throws {
        let child = try Screen(document: LoomCompiler.compile("""
        state time = ["hours": 9, "minutes": 5]
        VStack(spacing: 0, alignment: .leading) {
            TimePicker(time: time).frame(width: 120, height: 30).onChange { emit("time", newValue); time = newValue }
            TextField("Name").frame(width: 120, height: 30).id("name")
        }
        """), title: "", size: size, state: [:])
        var reported: [String] = []
        child.emitted = { _, args in
            let last = args.first ?? .null
            reported.append(["hours", "minutes", "seconds"].compactMap { last.fields?[$0]?.asInt }.map(String.init).joined(separator: ":"))
            return true
        }
        draw(child)
        let window = try Screen(document: LoomCompiler.compile("Media(\"screen:child\").fillWidth().fillHeight()"), title: "", size: size, state: [:])
        window.embedded = { $0 == "screen:child" ? child : nil }
        draw(window)
        let field = try layout(child).fields[0].frame
        window.click(CGPoint(x: field.midX, y: field.midY))
        draw(window)
        window.type("1")
        window.key("tab", modifiers: 0)
        window.type("2")
        XCTAssertEqual(reported, ["1:5", "1:2"])
        window.key("escape", modifiers: 0)
        XCTAssertFalse(window.editing)
    }
}
