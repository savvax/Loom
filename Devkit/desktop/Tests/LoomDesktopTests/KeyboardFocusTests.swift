@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
@testable import LoomCore
import XCTest

final class KeyboardFocusTests: DesktopTextTestCase {
    override var size: CGSize { CGSize(width: 200, height: 100) }
    override var holdsClock: Bool { true }

    private func press(_ screen: Screen, _ keys: String..., step: Double = 0) -> [String] {
        events = []
        for key in keys {
            let parts = key.split(separator: "+").map(String.init)
            let modifiers: UInt32 = parts.count > 1 ? 1 : 0
            if screen.editing || !screen.takes(parts[parts.count - 1], modifiers: modifiers) { screen.key(parts[parts.count - 1], modifiers: modifiers) }
            time += step
            screen.frame(step == 0 ? size : screen.size, scale: 1, time: step == 0 ? 0 : time)
        }
        return events
    }

    private func focusedID(_ screen: Screen) -> String? { screen.focused?.style.id }

    func testAScreenReaderHearsAndPressesTheFocusedControlInsideARow() throws {
        let screen = try open("""
        state on = true
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                Text("Anna")
                Button("Accept") { emit("accept") }
                Text("Decline").onTap { emit("decline") }
                Toggle(isOn: $on)
                TextField("Note")
                Text("Hold").onLongPress { emit("hold") }
                Text("Hidden").accessibility(role: "none").onTap { }
            }.onTap { emit("row") }
            Button("Last") { }
        }
        """)
        func heard(among labels: [String]) throws -> Access.Node {
            _ = press(screen, "tab")
            let nodes = screen.accessNodes(), focused = nodes.filter(\.focused)
            XCTAssertEqual(nodes.map(\.label), labels)
            XCTAssertEqual(focused.count, 1)
            return try XCTUnwrap(focused.first)
        }
        let row = try heard(among: ["Anna", "Last"])
        XCTAssertEqual(row.label, "Anna")
        for (label, role, event) in [("Accept", Access.Role.button, "accept"), ("Decline", .button, "decline"), ("Anna", .toggle, nil), ("Note", .field, nil), ("Hold", .text, nil)] as [(String, Access.Role, String?)] {
            let control = try heard(among: ["Anna", label, "Last"])
            XCTAssertEqual(control.label, label)
            XCTAssertEqual(control.role, role)
            XCTAssertNotEqual(control.id, row.id)
            events = []
            screen.perform(control, .press, value: .nan, text: "")
            XCTAssertEqual(events, event.map { [$0] } ?? [])
        }
        XCTAssertEqual(screen.runtime.value(of: "on"), .bool(false))
        XCTAssertEqual(try heard(among: ["Anna", "Last"]).label, "Last")
        XCTAssertEqual(try heard(among: ["Anna", "Last"]).id, row.id)
    }

    func testAnInputMethodMovesBetweenFieldsInsideATappableView() throws {
        let screen = try open("""
        VStack(spacing: 0) {
            Button("Before") { }
            VStack(spacing: 0) { TextField("First").id("first"); TextField("Second").id("second") }.onTap { }
        }
        """)
        XCTAssertTrue(screen.hasMultipleFields)
        var session: UInt64 = 0, id: String?
        screen.onFieldSync = { field, _ in (session, id) = (field?.editor.sessionID ?? 0, field?.element?.style.id) }
        XCTAssertTrue(screen.focus(on: "first"))
        for (action, expected) in [(UInt32(5), "second"), (5, "first"), (7, "second")] {
            XCTAssertTrue(screen.imePerformAction(action, session: session))
            XCTAssertEqual(id, expected)
        }
    }

    func testGlassControlsTakeTheSameKeys() throws {
        hold(GlassSetting.requested, .gpui) { GlassSetting.requested = $0 }
        hold(GlassSetting.supported, { true }) { GlassSetting.supported = $0 }
        let size = CGSize(width: 400, height: 300)
        let screen = try make("""
        state on = false
        state step = 0
        state tab = 1
        VStack(spacing: 10) {
            Toggle(isOn: $on).onChange { emit("switch", newValue) }.id("toggle")
            StepSlider(value: step, steps: ["S", "M", "L"]).frame(width: 200).onChange { step = newValue; emit("step", newValue) }.id("step")
            Segments(titles: ["One", "Two", "Three"], binding: $tab, glassSize: "xl").onTap { emit("tab", tab) }.id("tabs")
            ZStack {}.frame(width: 80, height: 40).glass(radius: 20, interactive: true).onTap { emit("glass") }.id("glass")
        }.frame(width: 400, height: 300)
        """, size: size)
        var sent = 0
        screen.painter.glass.send = { _ in sent += 1; return true }
        screen.painter.glassLabels.rasterize = { text, _, _, _ in GlassLabel(advance: Double(text.count) * 7) }
        screen.frame(size, scale: 1, time: 0)
        func lenses() -> LoomRustReader? { screen.hostedPage?.observe([.string("glassSegments"), .string("tabs")]) }
        var rendered = lenses()
        XCTAssertGreaterThan(screen.drawsRustPage ? try XCTUnwrap(rendered?.count()) : sent, 0)
        XCTAssertEqual(press(screen, "tab", "space", "enter", step: 1), ["switch true", "switch false"])
        XCTAssertEqual(press(screen, "tab", "right", "right", "left", step: 1), ["step 1", "step 2", "step 1"])
        XCTAssertEqual(press(screen, "tab", "space", "right", step: 1), ["tab 2"])
        let tabs = try XCTUnwrap(screen.focused)
        rendered = lenses()
        XCTAssertTrue(screen.drawsRustPage ? rendered?.count() != nil && rendered?.byte() == 1 : screen.painter.glassControl(tabs) != nil)
        XCTAssertEqual(screen.accessNodes().filter(\.focused).map(\.label), ["Three"])
        let ring = try XCTUnwrap(screen.focusRing).frame, control = screen.window(tabs).bounds(CGRect(origin: .zero, size: tabs.frame.size))
        XCTAssertEqual(ring, control.insetBy(dx: -3, dy: -3))
        XCTAssertEqual(press(screen, "tab", "space", step: 1), ["glass"])
        XCTAssertNil(screen.glassPull)
        XCTAssertTrue(screen.painter.swells.isEmpty)
        let segment = CGPoint(x: control.midX, y: control.midY)
        screen.down(segment, button: 0, clicks: 1, modifiers: 0)
        XCTAssertTrue(screen.drawsRustPage ? screen.hostedPage?.observe([.string("segmentInteraction"), .string("tabs")])?.firstFlag == true : screen.segmenting != nil)
        XCTAssertNil(screen.focused)
        screen.up(segment, button: 0, clicks: 1, modifiers: 0)
    }

    private func run(_ source: String, _ keys: String...) throws -> Screen {
        let screen = try make(source, size: size)
        _ = try pictureData(screen, keys.flatMap { ["--key", $0] })
        return screen
    }

    private let menuRows = """
    VStack(spacing: 0) {
        ZStack { Button("One") { emit("press") }.frame(width: 80, height: 40).id("one") }.frame(width: 200, height: 40).onMenu { emit("row", x, y, rootX, rootY) }
        Button("Two") { emit("press") }.frame(width: 200, height: 60).id("two").onMenu { emit("two", x, y, rootX, rootY) }
    }
    """

    func testTheMenuKeyOpensTheMenuAtTheFocusedControl() throws {
        for key in LoomSystem.current == .mac ? ["menu"] : ["menu", "shift-f10"] {
            let screen = try run(menuRows, key, "tab", key, "tab", key)
            XCTAssertEqual(events, ["row 100 20 100 20", "two 100 30 100 70"], key)
            XCTAssertEqual(focusedID(screen), "two")
        }
    }

    private let nameField = "state name = \"one two\"\nVStack { TextField(\"Name\", text: $name).id(\"name\").frame(width: 180, height: 30) }"

    func testTheMenuKeyAndARightClickOpenTheEditMenuAndKeepTheSelection() throws {
        let screen = try run(nameField, "tab", "home", "shift+right", "shift+right", "menu")
        XCTAssertEqual(screen.painter.field?.edit.selected, "on")
        XCTAssertEqual(screen.openMenu?.enabled, [.cut, .copy, .paste, .delete, .selectAll])
        let clicked = try run(nameField, "tab", "home", "right", "right", "shift+left", "shift+left")
        clicked.click(CGPoint(x: 16, y: 50), button: 1)
        XCTAssertEqual(clicked.openMenu?.enabled, screen.openMenu?.enabled)
        XCTAssertEqual(clicked.painter.field?.edit.caret, 0)
    }

    func testAnInputMethodThatMarksAWordAgainLeavesTheEditMenuOpen() throws {
        let screen = try run(nameField, "tab", "home", "menu"), session = try XCTUnwrap(screen.painter.field?.session)
        for (kind, range, text, isOpen) in [(2, nil, "", true), (1, 0..<3, "one", true), (1, 0..<3, "ones", false)] as [(UInt32, Range<Int>?, String, Bool)] {
            screen.edit(kind, session: session, range: range, text: text, selected: nil)
            XCTAssertEqual(screen.openMenu != nil, isOpen, text)
        }
        XCTAssertEqual(screen.painter.field?.edit.text, "ones two")
    }

    private var copies: [String] = []
    private func recordCopy(_ text: String) -> Bool {
        copies.append(text)
        return true
    }

    func testCopyFromTheEditMenuTakesTheSelectedWordThatAnInputMethodMarksMeanwhile() throws {
        hold(Screen.copy, recordCopy) { Screen.copy = $0 }
        for selected in [nil, 0..<3] as [Range<Int>?] {
            let screen = try run(nameField, "tab", "home", "shift+right", "shift+right", "shift+right", "menu"), session = try XCTUnwrap(screen.painter.field?.session)
            screen.edit(1, session: session, range: 0..<3, text: "one", selected: selected)
            XCTAssertEqual(screen.painter.field?.edit.marked, 0..<3)
            screen.choose(.copy)
            XCTAssertEqual(copies.popLast(), "one")
            XCTAssertNil(screen.openMenu)
            XCTAssertEqual(screen.painter.field?.edit.text, "one two")
        }
    }

    private func menuKey(_ screen: Screen, held: Bool = false) throws {
        Desktop.screen = screen
        key(0, UInt32(try XCTUnwrap(Screen.keys.firstIndex(of: "menu"))), held ? 32 : 0)
    }

    func testTheMenuKeyOpensNothingWhileHeldOrWithoutAMenu() throws {
        let screen = try open(menuRows)
        try menuKey(screen)
        _ = press(screen, "tab")
        try menuKey(screen, held: true)
        XCTAssertEqual(events, [])
        try menuKey(screen)
        XCTAssertEqual(events, ["row 100 20 100 20"])
        let off = try open("ZStack { Button(\"One\") { }.frame(width: 80, height: 40) }.frame(width: 200, height: 100).disabled(true).onMenu { emit(\"off\") }")
        _ = press(off, "tab")
        try menuKey(off)
        XCTAssertEqual(events, [])
    }

    func testAnOpenMenuOfAnEmbeddedScreenTakesTheKeysBeforeItsFocusedControl() throws {
        hold(Screen.copy, recordCopy) { Screen.copy = $0 }
        let window = try open("Media(\"screen:child\").fillWidth().fillHeight()")
        let child = try open("ZStack(alignment: .topLeading) { VStack(spacing: 0, alignment: .leading) { Button(\"Press\") { emit(\"pressed\") }.id(\"button\").frame(width: 200, height: 40); Text(\"Copyable\").onLink { }.id(\"text\") } }.fillWidth().fillHeight()")
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        _ = press(child, "tab")
        XCTAssertEqual(focusedID(child), "button")
        let text = try XCTUnwrap(child.hit(CGPoint(x: 10, y: 45)) { $0.style.id == "text" }?.element)
        let point = CGPoint(x: text.frame.minX + 10, y: text.frame.midY)
        for key in ["enter", "space"] {
            window.down(point, button: 1, clicks: 1, modifiers: 0)
            XCTAssertNotNil(child.openMenu)
            XCTAssertEqual(press(window, key), [], key)
            XCTAssertNotNil(child.openMenu, key)
            XCTAssertEqual(press(window, "escape"), [])
            XCTAssertNil(child.openMenu, key)
            XCTAssertEqual(focusedID(child), "button", key)
        }
        window.down(point, button: 1, clicks: 1, modifiers: 0)
        XCTAssertEqual(press(window, "down", "enter"), [])
        XCTAssertEqual(copies, ["Copyable"])
        XCTAssertNil(child.openMenu)
        XCTAssertEqual(press(window, "enter"), ["pressed"])
    }

    func testTheEditMenuOpensUnderTheCaretInAnEmbeddedScreenToo() throws {
        let size = CGSize(width: 400, height: 600)
        let window = try open("VStack(spacing: 0) { Rect().frame(width: 400, height: 20); Media(\"screen:child\").fillWidth().fillHeight() }", size: size)
        let child = try open(nameField, size: size)
        window.embedded = { $0 == "screen:child" ? child : nil }
        window.frame(size, scale: 1, time: 0)
        XCTAssertTrue(child.focus(on: "name"))
        child.key("home", modifiers: 0)
        for _ in 0..<3 { child.key("right", modifiers: 0) }
        try menuKey(window)
        XCTAssertNil(window.openMenu)
        let menu = try XCTUnwrap(child.openMenu), session = try XCTUnwrap(child.painter.field?.session)
        let caret = try XCTUnwrap(child.caret(session, 3..<3))
        XCTAssertGreaterThan(caret.minX, 130)
        XCTAssertEqual(menu.frame.minX, caret.minX, accuracy: 0.01)
        XCTAssertEqual(menu.frame.minY, caret.maxY, accuracy: 0.01)
        child.key("down", modifiers: 0)
        let selected = try XCTUnwrap(child.openMenu?.selected)
        try menuKey(window)
        XCTAssertEqual(child.openMenu?.selected, selected)
    }
}
