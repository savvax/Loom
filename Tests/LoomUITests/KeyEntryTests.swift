import AppKit
import LoomCoreAnimationCA
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

func fieldPasteboard(_ test: XCTestCase) -> NSPasteboard {
    let board = NSPasteboard.withUniqueName()
    let previous = LoomHostPasteboard.board
    LoomHostPasteboard.board = board
    test.addTeardownBlock {
        LoomHostPasteboard.board = previous
        board.releaseGlobally()
    }
    return board
}

final class PasteboardReads: NSObject, NSPasteboardItemDataProvider {
    var count = 0

    func pasteboard(_ pasteboard: NSPasteboard?, item: NSPasteboardItem, provideDataForType type: NSPasteboard.PasteboardType) {
        count += 1
        item.setString("7", forType: type)
    }
}

final class ImagesAskedWhileDrawing: LoomImageSource {
    var asked: () -> Void = {}

    func handles(_ name: String) -> Bool { true }

    func loadImage(_ name: String, size: CGSize, scale: CGFloat, update: @escaping (CGImage?, Bool) -> Void) -> LoomImageRequest? {
        let now = asked
        asked = {}
        now()
        return nil
    }
}

final class KeyEntryTests: XCTestCase {
    func make(text: String = "12.5", selection: [Int] = [4, 4], locked: Bool = false) throws -> (NSWindow, LoomView) {
        let doc = try LoomCompiler.compile("""
        state text = "\(text)"
        state sel = \(selection)
        state locked = \(locked)
        state edits = []
        state submits = 0
        VStack(spacing: 0) {
            Button("Before") { }.id("before")
            ZStack {
                Text(text)
                KeyEntry(text: text, selection: sel).fillWidth().fillHeight().id("entry").disabled(locked)
                    .accessibility(label: "Amount", value: text + " TON")
                    .onChange { edits = edits + [newValue] }.onTap { submits += 1 }
            }.frame(width: 200, height: 40)
            Button("After") { }.id("after")
        }.padding(20)
        """)
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
        let view = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), frame: NSRect(x: 0, y: 0, width: 300, height: 200), trust: .app)
        window.contentView = view
        view.updateNow()
        return (window, view)
    }

    func entry(_ view: LoomView) throws -> KeyEntryLayer {
        let e = try XCTUnwrap(view.element(id: "entry"))
        XCTAssertEqual(e.kind, .keyEntry)
        return try XCTUnwrap(e.renderObject as? KeyEntryLayer)
    }

    func key(_ code: UInt16, _ entry: KeyEntryLayer, _ characters: String, _ flags: NSEvent.ModifierFlags = []) {
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: entry.view?.window?.windowNumber ?? 0, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)!
        entry.responder.keyDown(with: event)
    }

    func edits(_ view: LoomView) -> [LoomRecord] {
        guard case let .list(items) = view.runtime.value(of: "edits") ?? .null else { return [] }
        return items.compactMap { item -> LoomRecord? in
            guard case let .record(fields) = item else { return nil }
            return fields
        }
    }

    func describe(_ fields: LoomRecord) -> String {
        let kind = fields["kind"]?.text ?? ""
        switch kind {
        case "insert", "paste", "set": return kind + ":" + (fields["text"]?.text ?? "")
        case "command": return (fields["name"]?.text ?? "") + (fields["shift"]?.isTruthy == true ? "+shift" : "")
        case "focus": return fields["focused"]?.isTruthy == true ? "focus" : "blur"
        case "select": return "select:\(fields["start"]?.asInt ?? -1)-\(fields["end"]?.asInt ?? -1)"
        default: return kind
        }
    }

    func log(_ view: LoomView) -> [String] {
        edits(view).map(describe).filter { $0 != "focus" && $0 != "blur" }
    }

    func testItIsAFocusableEntryOverTheElementWithoutAView() throws {
        let (window, view) = try make()
        let field = try entry(view)
        let e = try XCTUnwrap(view.element(id: "entry"))
        XCTAssertEqual(field.frame.size, e.frame.size)
        XCTAssertEqual(field.text, "12.5")
        XCTAssertEqual(field.selection, 4..<4)
        XCTAssertTrue(view.subviews.isEmpty)
        XCTAssertTrue(view.firstTextInputResponder() === field.responder)
        view.focus(e)
        XCTAssertTrue(window.firstResponder === field.responder)
        XCTAssertTrue(view.focusesKeyEntry)
        XCTAssertTrue(view.focusesKeyField)
        XCTAssertTrue(view.keyFieldTakes(123))
        XCTAssertEqual(edits(view).map(describe), ["focus"])
    }

    func testTypedCharactersAndEditingKeysArriveAsRecords() throws {
        let (window, view) = try make()
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        key(18, field, "1")
        key(47, field, ".")
        key(43, field, ",")
        key(51, field, "\u{7F}")
        key(117, field, "\u{F728}")
        key(123, field, "\u{F702}")
        key(124, field, "\u{F703}")
        key(123, field, "\u{F702}", .shift)
        key(115, field, "\u{F729}")
        key(119, field, "\u{F72B}")
        key(119, field, "\u{F72B}", .shift)
        key(126, field, "\u{F700}")
        key(125, field, "\u{F701}")
        key(123, field, "\u{F702}", .command)
        key(124, field, "\u{F703}", .command)
        XCTAssertEqual(log(view), [
            "insert:1", "insert:.", "insert:,", "deleteBackward", "deleteForward",
            "left", "right", "left+shift", "home", "end", "end+shift", "home", "end", "home", "end",
        ])
    }

    func testReturnSubmitsTabMovesFocusAndSelectAllIsACommand() throws {
        let (window, view) = try make()
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        key(36, field, "\r")
        XCTAssertEqual(view.runtime.value(of: "submits")?.asInt, 1)
        field.responder.selectAll(nil)
        XCTAssertEqual(log(view), ["selectAll"])
        key(48, field, "\t")
        XCTAssertFalse(window.firstResponder === field.responder)
        XCTAssertEqual(view.focused?.style.id, "after")
        XCTAssertEqual(edits(view).map(describe).last, "blur")
    }

    func testPasteSendsThePasteboardTextAndCopyTakesTheSelection() throws {
        let (window, view) = try make(text: "1234.5", selection: [1, 3])
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        let pasteboard = fieldPasteboard(self)
        field.responder.copy(nil)
        XCTAssertEqual(pasteboard.string(forType: .string), "23")
        pasteboard.clearContents()
        pasteboard.setString("7,25", forType: .string)
        field.responder.paste(nil)
        field.responder.cut(nil)
        XCTAssertEqual(pasteboard.string(forType: .string), "23")
        XCTAssertEqual(log(view), ["paste:7,25", "cut"])
        XCTAssertEqual(pasteboard.pasteboardItems?.map(\.types), [[.string]])
    }

    func testTheMenuOffersPasteOnlyWithTextOnThePasteboard() throws {
        let (window, view) = try make(text: "12345", selection: [1, 3])
        let field = try entry(view)
        let pasteboard = fieldPasteboard(self)
        defer { window.close() }
        func enabled(_ action: Selector) -> Bool { field.responder.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")) }
        window.makeFirstResponder(field.responder)
        pasteboard.clearContents()
        XCTAssertFalse(enabled(#selector(LoomKeyEntryResponder.paste(_:))))
        pasteboard.setData(Data([1]), forType: .png)
        XCTAssertFalse(enabled(#selector(LoomKeyEntryResponder.paste(_:))))
        pasteboard.clearContents()
        pasteboard.setString("7", forType: .string)
        XCTAssertTrue(enabled(#selector(LoomKeyEntryResponder.paste(_:))))
        XCTAssertTrue(enabled(#selector(LoomKeyEntryResponder.copy(_:))))
        XCTAssertTrue(enabled(#selector(LoomKeyEntryResponder.cut(_:))))
        XCTAssertTrue(enabled(#selector(NSResponder.selectAll(_:))))
        XCTAssertEqual(log(view), [])
    }

    func testARemovedEntryKeepsNoTextAndGivesUpTheKeyboard() throws {
        let doc = try LoomCompiler.compile("""
        state shown = true
        state edits = []
        VStack { if shown { KeyEntry(text: "12345", selection: [1, 3]).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] } } }
        """)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        let window = makeWindow(view)
        defer { window.close() }
        view.updateNow()
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        XCTAssertEqual(field.selectedText, "23")
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        XCTAssertEqual([field.text, field.selectedText], ["", ""])
        XCTAssertFalse(window.firstResponder === field.responder)
        XCTAssertEqual(edits(view).map(describe), ["focus", "blur"])
    }

    func testAHiddenEntryReportsThatItLeftInTheSameUpdate() throws {
        for part in ["hidden(away)", "opacity(away ? 0 : 1)"] {
            let doc = try LoomCompiler.compile("""
            state away = false
            state edits = []
            VStack { VStack { KeyEntry(text: "12345", selection: [1, 3]).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] } }.\(part) }
            """)
            let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
            let window = makeWindow(view)
            defer { window.close() }
            view.updateNow()
            let field = try entry(view)
            window.makeFirstResponder(field.responder)
            view.runtime.set("away", .bool(true))
            view.updateNow()
            XCTAssertFalse(window.firstResponder === field.responder, part)
            XCTAssertEqual(field.text, "", part)
            XCTAssertEqual(edits(view).map(describe), ["focus", "blur"], part)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
            XCTAssertEqual(edits(view).map(describe), ["focus", "blur"], part)
        }
    }

    func testClicksReportThePointAndWhetherTheEntryWasFocused() throws {
        let (window, view) = try make()
        let field = try entry(view)
        let point = view.convert(view.content.convert(NSPoint(x: 30, y: 10), from: field), to: nil)
        let down = NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        let up = NSEvent.mouseEvent(with: .leftMouseUp, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 0)!
        XCTAssertTrue(view.acceptsFirstMouse(for: down))
        view.mouseDown(with: down)
        view.mouseUp(with: up)
        view.mouseDown(with: down)
        let clicks = edits(view).filter { $0["kind"]?.text == "click" }
        XCTAssertEqual(clicks.count, 2)
        XCTAssertEqual(clicks.map { $0["wasFocused"]?.isTruthy }, [false, true])
        XCTAssertEqual(clicks.first?["x"]?.asDouble ?? -1, 30, accuracy: 0.001)
        XCTAssertTrue(window.firstResponder === field.responder)
    }

    func testLockedEntryIgnoresEdits() throws {
        let (window, view) = try make(locked: true)
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        key(18, field, "1")
        key(51, field, "\u{7F}")
        field.responder.paste(nil)
        field.responder.selectAll(nil)
        field.accessibilityEntry.setAccessibilityValue("5")
        XCTAssertFalse(field.accessibilityEntry.accessibilityPerformConfirm())
        XCTAssertEqual(log(view), [])
    }

    func testTheClipboardIsReadOnlyByAnAllowedPasteOrItsMenuItem() throws {
        let pasteboard = fieldPasteboard(self)
        for (state, pastes) in [("locked", true), ("busy", true), ("locked", false), ("busy", false)] {
            let doc = try LoomCompiler.compile("""
            state locked = false
            state busy = false
            state edits = []
            VStack { KeyEntry(text: "12345", selection: [1, 3]).disabled(locked).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] } }.busy(busy)
            """)
            let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
            let window = makeWindow(view)
            defer { window.close() }
            view.updateNow()
            let field = try entry(view), reads = PasteboardReads(), item = NSPasteboardItem()
            item.setDataProvider(reads, forTypes: [.string])
            pasteboard.clearContents()
            pasteboard.writeObjects([item])
            func read() -> Bool {
                if pastes { field.responder.paste(nil); return !log(view).isEmpty }
                return field.responder.validateMenuItem(NSMenuItem(title: "", action: #selector(LoomKeyEntryResponder.paste(_:)), keyEquivalent: ""))
            }
            window.makeFirstResponder(field.responder)
            field.responder.selectAll(nil)
            for action in [#selector(LoomKeyEntryResponder.copy(_:)), #selector(LoomKeyEntryResponder.cut(_:)), #selector(NSResponder.selectAll(_:))] {
                XCTAssertTrue(field.responder.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")))
            }
            view.runtime.set("edits", .list([]))
            view.runtime.set(state, .bool(true))
            view.updateNow()
            XCTAssertFalse(read(), state)
            XCTAssertEqual(reads.count, 0, state)
            view.runtime.set(state, .bool(false))
            view.updateNow()
            XCTAssertTrue(read(), state)
            XCTAssertEqual(reads.count, 1, state)
        }
    }

    func testAWindowFreedWithAFocusedFieldLeavesItOnce() throws {
        for handler in ["", ".onChange { edits = edits + [newValue] }"] {
            for change in ["", "count"] {
                let view = LoomView(document: try LoomCompiler.compile("""
                state edits = []
                state count = 0
                VStack { Text("\\(count)"); KeyEntry(text: "1", selection: [1, 1]).frame(width: 100, height: 30).id("entry")\(handler) }
                """), frame: NSRect(x: 0, y: 0, width: 300, height: 100))
                weak var freed: NSWindow?
                try autoreleasepool {
                    let window = NSWindow(contentRect: view.frame, styleMask: .titled, backing: .buffered, defer: true)
                    window.isReleasedWhenClosed = false
                    window.contentView?.addSubview(view)
                    freed = window
                    view.updateNow()
                    let field = try entry(view)
                    XCTAssertTrue(window.makeFirstResponder(field.responder))
                    if !change.isEmpty { view.runtime.set(change, .int(1)) }
                }
                XCTAssertNil(freed)
                XCTAssertNil(view.window)
                view.updateNow()
                XCTAssertEqual(edits(view).map(describe), handler.isEmpty ? [] : ["focus", "blur"])
            }
        }
    }

    func testKeysThatComeWhileThePageDrawsArriveInOrder() throws {
        for focusesBefore in [true, false] {
            let images = ImagesAskedWhileDrawing()
            let view = LoomView(document: try LoomCompiler.compile("""
            state edits = []
            state pictured = false
            VStack { KeyEntry(text: "1", selection: [1, 1]).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] }; if pictured { Image("peer:1").frame(width: 20, height: 20) } }
            """), frame: NSRect(x: 0, y: 0, width: 300, height: 100), images: images)
            let window = makeWindow(view)
            defer { window.close() }
            view.updateNow()
            let field = try entry(view)
            if focusesBefore {
                window.makeFirstResponder(field.responder)
                field.responder.insertText("1")
            }
            var early: [String]?
            images.asked = {
                window.makeFirstResponder(field.responder)
                field.responder.insertText("2")
                field.responder.insertText("3")
                early = self.edits(view).map(self.describe)
            }
            view.runtime.set("pictured", .bool(true))
            view.updateNow()
            view.rustPage?.flushPendingSync()
            let before = focusesBefore ? ["focus", "insert:1"] : []
            XCTAssertEqual(early, before)
            field.responder.insertText("4")
            XCTAssertEqual(edits(view).map(describe), before + (focusesBefore ? [] : ["focus"]) + ["insert:2", "insert:3", "insert:4"])
        }
    }

    func testAKeyAfterThePageLostItsFocusTakesItBack() throws {
        let (window, view) = try make()
        let field = try entry(view)
        window.makeFirstResponder(field.responder)
        for text in ["1", "2"] {
            view.rustPage?.type([.int(16), .int(-1)])
            field.responder.insertText(text)
        }
        XCTAssertEqual(edits(view).map(describe), ["focus", "blur", "focus", "insert:1", "blur", "focus", "insert:2"])
    }

    func testPastingWithoutTextOnThePasteboardSendsNothing() throws {
        let (window, view) = try make()
        let field = try entry(view)
        let pasteboard = fieldPasteboard(self)
        window.makeFirstResponder(field.responder)
        pasteboard.clearContents()
        field.responder.paste(nil)
        field.responder.insertText("")
        XCTAssertEqual(log(view), [])
    }

    func testAnEntryLockedOrBusyBeforeItsFocusCanBeCopiedAndLeftWithTab() throws {
        let pasteboard = fieldPasteboard(self)
        for (own, modifiers) in [(".disabled(true)", ""), ("", ".busy(true)")] {
            for (flags, next) in [(NSEvent.ModifierFlags(), "after"), (.shift, "before")] {
                let doc = try LoomCompiler.compile("""
                state edits = []
                VStack {
                    Button("Before") { }.id("before")
                    VStack { KeyEntry(text: "12345", selection: [1, 3])\(own).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] } }\(modifiers)
                    Button("After") { }.id("after")
                }
                """)
                let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 200))
                let window = makeWindow(view)
                defer { window.close() }
                view.updateNow()
                let field = try entry(view)
                XCTAssertTrue(window.makeFirstResponder(field.responder), own + modifiers)
                XCTAssertTrue(field.responder.validateMenuItem(NSMenuItem(title: "", action: #selector(LoomKeyEntryResponder.copy(_:)), keyEquivalent: "")), own + modifiers)
                XCTAssertTrue(field.responder.validateMenuItem(NSMenuItem(title: "", action: nil, keyEquivalent: "")), own + modifiers)
                XCTAssertTrue(field.responder.validateMenuItem(NSMenuItem(title: "", action: Selector(("undo:")), keyEquivalent: "")), own + modifiers)
                pasteboard.clearContents()
                field.responder.copy(nil)
                XCTAssertEqual(pasteboard.string(forType: .string), "23", own + modifiers)
                field.responder.cut(nil)
                XCTAssertEqual(edits(view).map(describe), ["focus"], own + modifiers)
                key(48, field, "\t", flags)
                XCTAssertEqual(edits(view).map(describe), ["focus", "blur"], own + modifiers)
                XCTAssertEqual(view.focused?.style.id, next, own + modifiers)
            }
        }
    }

    func testVoiceOverReadsRangesInUTF16AndNoEmptyLabels() throws {
        let (_, view) = try make(text: "1🇫🇷5", selection: [1, 2])
        let spoken = try entry(view).accessibilityEntry
        XCTAssertEqual(spoken.accessibilityVisibleCharacterRange(), NSRange(location: 0, length: 6))
        XCTAssertEqual(spoken.accessibilitySelectedTextRange(), NSRange(location: 1, length: 4))
        XCTAssertEqual(spoken.accessibilityString(for: NSRange(location: 5, length: 40)), "5")
        XCTAssertEqual(spoken.accessibilityString(for: NSRange(location: 1, length: 4)), "🇫🇷")
        XCTAssertEqual(spoken.accessibilityString(for: NSRange(location: 40, length: 2)), "")
        let plain = LoomView(document: try LoomCompiler.compile("VStack { KeyEntry(text: \"1\", selection: [1, 1]).frame(width: 100, height: 30).id(\"entry\") }"), frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        let window = makeWindow(plain)
        defer { window.close() }
        plain.updateNow()
        XCTAssertNil(try entry(plain).accessibilityEntry.accessibilityLabel())
        XCTAssertNil(try entry(plain).accessibilityEntry.accessibilityValueDescription())
    }

    func testVoiceOverCannotEditOrSubmitABusyEntry() throws {
        let doc = try LoomCompiler.compile("""
        state saving = true
        state edits = []
        state submits = 0
        VStack {
            KeyEntry(text: "5", selection: [1, 1]).frame(width: 100, height: 30).id("entry")
                .onChange { edits = edits + [newValue] }.onTap { submits += 1 }
        }.busy(saving)
        """)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        let window = makeWindow(view)
        defer { window.close() }
        view.updateNow()
        let field = try entry(view)
        XCTAssertTrue(view.accessibilityChildren()?.contains { ($0 as AnyObject) === field.accessibilityEntry } ?? false)
        field.accessibilityEntry.setAccessibilityValue("7")
        field.accessibilityEntry.setAccessibilitySelectedTextRange(NSRange(location: 0, length: 1))
        XCTAssertFalse(field.accessibilityEntry.accessibilityPerformConfirm())
        XCTAssertEqual(log(view), [])
        XCTAssertEqual(view.runtime.value(of: "submits")?.asInt, 0)
        view.runtime.set("saving", .bool(false))
        view.updateNow()
        field.accessibilityEntry.setAccessibilityValue("7")
        XCTAssertTrue(field.accessibilityEntry.accessibilityPerformConfirm())
        XCTAssertEqual(log(view), ["set:7"])
        XCTAssertEqual(view.runtime.value(of: "submits")?.asInt, 1)
    }

    func testABusyEntryTakesNoTextSelectionOrDragFromOutsideTheKeyboard() throws {
        let doc = try LoomCompiler.compile("""
        state saving = false
        state edits = []
        state submits = 0
        VStack {
            KeyEntry(text: "12", selection: [0, 1]).frame(width: 100, height: 30).id("entry")
                .onChange { edits = edits + [newValue] }.onTap { submits += 1 }
        }.busy(saving)
        """)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        let window = makeWindow(view)
        defer { window.close() }
        view.updateNow()
        let field = try entry(view)
        func event(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
            let point = view.convert(view.content.convert(NSPoint(x: x, y: 10), from: field), to: nil)
            return NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        }
        func enabled(_ action: Selector) -> Bool { field.responder.validateMenuItem(NSMenuItem(title: "", action: action, keyEquivalent: "")) }
        view.mouseDown(with: event(.leftMouseDown, 20))
        XCTAssertTrue(enabled(#selector(NSResponder.selectAll(_:))))
        view.runtime.set("saving", .bool(true))
        view.updateNow()
        view.mouseDragged(with: event(.leftMouseDragged, 60))
        field.responder.insertText("7")
        field.responder.doCommand(by: #selector(NSResponder.deleteBackward(_:)))
        field.responder.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        field.responder.selectAll(nil)
        XCTAssertEqual(log(view), ["click"])
        XCTAssertEqual(view.runtime.value(of: "submits")?.asInt, 0)
        XCTAssertFalse(enabled(#selector(NSResponder.selectAll(_:))))
        XCTAssertFalse(enabled(#selector(LoomKeyEntryResponder.cut(_:))))
        XCTAssertTrue(enabled(#selector(LoomKeyEntryResponder.copy(_:))))
        view.runtime.set("saving", .bool(false))
        view.updateNow()
        field.responder.insertText("7")
        XCTAssertEqual(log(view), ["click", "insert:7"])
    }

    func testVoiceOverSeesATextFieldAndCanSetItsValue() throws {
        let (window, view) = try make(text: "1234.5", selection: [2, 4])
        let field = try entry(view)
        XCTAssertEqual(field.accessibilityEntry.accessibilityRole(), .textField)
        XCTAssertEqual(field.accessibilityEntry.accessibilityLabel(), "Amount")
        XCTAssertEqual(field.accessibilityEntry.accessibilityValue() as? String, "1234.5")
        XCTAssertEqual(field.accessibilityEntry.accessibilityValueDescription(), "1234.5 TON")
        XCTAssertEqual(field.accessibilityEntry.accessibilitySelectedTextRange(), NSRange(location: 2, length: 2))
        XCTAssertEqual(field.accessibilityEntry.accessibilitySelectedText(), "34")
        XCTAssertEqual(field.accessibilityEntry.accessibilityNumberOfCharacters(), 6)
        XCTAssertTrue(field.accessibilityEntry.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.setAccessibilityValue(_:))))
        XCTAssertTrue(view.accessibilityChildren()?.contains { ($0 as AnyObject) === field.accessibilityEntry } ?? false)
        field.accessibilityEntry.setAccessibilityValue("7")
        field.accessibilityEntry.setAccessibilitySelectedTextRange(NSRange(location: 1, length: 3))
        XCTAssertEqual(log(view), ["set:7", "select:1-4"])
        field.accessibilityEntry.setAccessibilityFocused(true)
        XCTAssertTrue(window.firstResponder === field.responder)
    }

    func testTheDocumentDrivesTextAndSelection() throws {
        let (_, view) = try make()
        let field = try entry(view)
        view.runtime.set("text", .string("9.75"))
        view.runtime.set("sel", .list([.int(0), .int(4)]))
        view.updateNow()
        XCTAssertEqual(field.text, "9.75")
        XCTAssertEqual(field.selection, 0..<4)
        XCTAssertEqual(field.accessibilityEntry.accessibilitySelectedText(), "9.75")
    }

    func testADragAfterThePressReportsItsPointUntilTheRelease() throws {
        let (window, view) = try make()
        let field = try entry(view)
        func event(_ type: NSEvent.EventType, _ x: CGFloat) -> NSEvent {
            let point = view.convert(view.content.convert(NSPoint(x: x, y: 10), from: field), to: nil)
            return NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1)!
        }
        view.mouseDown(with: event(.leftMouseDown, 20))
        view.mouseDragged(with: event(.leftMouseDragged, 60))
        view.mouseDragged(with: event(.leftMouseDragged, 260))
        view.mouseUp(with: event(.leftMouseUp, 260))
        view.mouseDragged(with: event(.leftMouseDragged, 90))
        let drags = edits(view).filter { $0["kind"]?.text == "drag" }
        XCTAssertEqual(drags.map { $0["x"]?.asDouble ?? -1 }, [60, 260])
        XCTAssertEqual(log(view).first, "click")
    }

    func testThePointerIsAnIBeamOverTheEntry() throws {
        let (_, view) = try make()
        let field = try entry(view)
        XCTAssertEqual(view.keyEntryCursorName(at: view.content.convert(NSPoint(x: 30, y: 10), from: field)), "iBeam")
        XCTAssertNil(view.keyEntryCursorName(at: CGPoint(x: 2, y: 2)))
    }

    func testRemovingTheEntryDropsItsFocus() throws {
        let doc = try LoomCompiler.compile("""
        state shown = true
        state edits = []
        VStack { if shown { KeyEntry(text: "1", selection: [1, 1]).frame(width: 100, height: 30).id("entry").onChange { edits = edits + [newValue] } } }
        """)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        let window = makeWindow(view)
        defer { window.close() }
        view.updateNow()
        XCTAssertTrue(view.focusField(id: "entry"))
        XCTAssertTrue(view.focusesKeyEntry)
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        XCTAssertFalse(window.firstResponder is LoomKeyFieldResponder)
        XCTAssertFalse(view.focusesKeyEntry)
    }
}
