import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class CodeFieldTests: XCTestCase {
    func make(count: Int = 5, code: String = "", locked: Bool = false) throws -> (NSWindow, LoomView) {
        let doc = try LoomCompiler.compile("""
        state code = "\(code)"
        state locked = \(locked)
        state edits = []
        state submits = []
        VStack(spacing: 0) { CodeField(count: \(count), code: $code).frame(width: \(count * 48 + 12), height: 40).disabled(locked).id("code").accessibility("Code").onChange { edits = edits + [newValue] }.onTap { submits = submits + [code] } }.padding(20)
        """)
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 400, height: 100))
        let view = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), frame: NSRect(x: 0, y: 0, width: 400, height: 100), trust: .app)
        window.contentView = view
        view.updateNow()
        return (window, view)
    }

    func field(_ view: LoomView) throws -> CodeFieldLayer {
        let e = try XCTUnwrap(view.element(id: "code"))
        return try XCTUnwrap(e.renderObject as? CodeFieldLayer)
    }

    func key(_ code: UInt16, _ field: CodeFieldLayer, _ characters: String = "", modifiers: NSEvent.ModifierFlags = []) {
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: field.view?.window?.windowNumber ?? 0, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)!
        field.responder.keyDown(with: event)
    }

    func digit(_ d: Int, _ field: CodeFieldLayer) {
        key([29, 18, 19, 20, 21, 23, 22, 26, 28, 25][d], field, "\(d)")
    }

    func kinds(_ view: LoomView) -> [String] {
        guard case let .list(items) = slot(view, "edits") else { return [] }
        return items.map { item in
            guard case let .record(r) = item else { return "" }
            return r["kind"]?.text ?? ""
        }
    }

    func submits(_ view: LoomView) -> [String] {
        guard case let .list(items) = slot(view, "submits") else { return [] }
        return items.map(\.text)
    }

    func cells(_ f: CodeFieldLayer) -> [CALayer] {
        f.cellLayers
    }

    func testCellsUseTheLegacyGeometry() throws {
        let (w, view) = try make(count: 6, code: "12")
        let f = try field(view)
        XCTAssertEqual(view.element(id: "code")?.kind, .codeField)
        XCTAssertEqual(f.frame.size, CGSize(width: 300, height: 40))
        let c = cells(f)
        XCTAssertEqual(c.count, 6)
        XCTAssertEqual(c.map(\.frame.minX), [10, 58, 106, 154, 202, 250])
        XCTAssertEqual(c[0].frame.size, CGSize(width: 40, height: 40))
        XCTAssertEqual(c[0].cornerRadius, 10)
        XCTAssertEqual(c[0].backgroundColor, LoomTheme.light.color(nil, default: "surface"))
        let digit = try XCTUnwrap(c[0].sublayers?.first as? LoomTimeTextLayer)
        XCTAssertEqual(digit.string, "1")
        XCTAssertEqual(digit.frame.minY, 7)
        XCTAssertEqual(digit.frame.minX, ((40 - digit.frame.width) / 2).rounded())
        XCTAssertNil(c[2].sublayers?.first)
        XCTAssertTrue(view.hasTextInput)
        XCTAssertTrue(view.firstTextInputResponder() === f.responder)
        w.close()
    }

    func testABoundCodePutsOneDecimalDigitInEachCell() throws {
        let (w, view) = try make(code: "十2345")
        defer { w.close() }
        let f = try field(view)
        XCTAssertEqual(f.code, "2345")
        XCTAssertEqual(f.digits, [2, 3, 4, 5, nil])
        f.invoke()
        XCTAssertEqual(submits(view), [])
        f.focus(4)
        digit(6, f)
        XCTAssertEqual(slot(view, "code").text, "23456")
        XCTAssertEqual(submits(view), ["23456"])
    }

    func testFocusBordersTheFirstEmptyCellAndLockingClearsIt() throws {
        let (w, view) = try make(code: "12")
        let f = try field(view)
        XCTAssertTrue(view.focusField(id: "code"))
        XCTAssertEqual(f.focusedCell, 2)
        let accent = LoomTheme.light.color(nil, default: "accent")
        XCTAssertEqual(cells(f).map { $0.borderColor == accent }, [false, false, true, false, false])
        view.runtime.set("locked", .bool(true))
        view.updateNow()
        XCTAssertTrue(cells(f).allSatisfy { $0.borderColor != accent })
        let digit = try XCTUnwrap(cells(f)[0].sublayers?.first as? LoomTimeTextLayer)
        XCTAssertEqual(digit.color, LoomTheme.light.color(nil, default: "secondary"))
        w.close()
    }

    func testTypingFillsCellsMovesRightAndSubmitsOnTheLastCell() throws {
        let (w, view) = try make(count: 4)
        let f = try field(view)
        XCTAssertTrue(view.focusField(id: "code"))
        digit(1, f)
        XCTAssertEqual(f.focusedCell, 1)
        digit(2, f)
        digit(3, f)
        XCTAssertEqual(submits(view), [])
        digit(4, f)
        view.updateNow()
        XCTAssertEqual(slot(view, "code"), .string("1234"))
        XCTAssertEqual(kinds(view), ["type", "type", "type", "type"])
        XCTAssertEqual(submits(view), ["1234"])
        XCTAssertEqual(f.focusedCell, 3)
        f.focus(1)
        digit(7, f)
        XCTAssertEqual(f.focusedCell, 2)
        XCTAssertEqual(submits(view), ["1234"])
        w.close()
    }

    func testLastCellMovesToTheFirstEmptyCell() throws {
        let (w, view) = try make(count: 4)
        let f = try field(view)
        f.focus(3)
        digit(9, f)
        XCTAssertEqual(f.focusedCell, 0)
        XCTAssertEqual(submits(view), [])
        w.close()
    }

    func testDeleteClearsAndMovesLeft() throws {
        let (w, view) = try make(count: 4, code: "123")
        let f = try field(view)
        f.focus(2)
        key(51, f)
        view.updateNow()
        XCTAssertEqual(slot(view, "code"), .string("12"))
        XCTAssertEqual(f.focusedCell, 1)
        XCTAssertEqual(kinds(view), ["delete"])
        f.focus(0)
        key(51, f)
        key(51, f)
        XCTAssertEqual(f.focusedCell, 0)
        view.updateNow()
        XCTAssertEqual(slot(view, "code"), .string("2"))
        w.close()
    }

    func testTabAndArrowsWrapAndTabFromTheLastFullCellSubmits() throws {
        let (w, view) = try make(count: 3, code: "12")
        let f = try field(view)
        f.focus(0)
        key(123, f)
        XCTAssertEqual(f.focusedCell, 2)
        key(124, f)
        XCTAssertEqual(f.focusedCell, 0)
        key(48, f)
        XCTAssertEqual(f.focusedCell, 1)
        XCTAssertEqual(submits(view), [])
        f.focus(2)
        digit(3, f)
        XCTAssertEqual(submits(view), ["123"])
        f.focus(2)
        key(48, f)
        XCTAssertEqual(f.focusedCell, 0)
        XCTAssertEqual(submits(view), ["123", "123"])
        f.focus(2)
        let shiftTab = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.shift], timestamp: 0, windowNumber: w.windowNumber, context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48)!
        _ = f.keyDown(shiftTab)
        XCTAssertEqual(f.focusedCell, 1)
        XCTAssertEqual(submits(view), ["123", "123"])
        f.focus(0)
        _ = f.keyDown(shiftTab)
        XCTAssertEqual(f.focusedCell, 2)
        XCTAssertEqual(submits(view), ["123", "123"])
        w.close()
    }

    func testShiftTabMovesLeftWithoutSubmitting() throws {
        let (w, view) = try make(count: 4, code: "1234")
        defer { w.close() }
        let f = try field(view)
        f.focus(3)
        for expected in [2, 1, 0, 3] {
            key(48, f, modifiers: .shift)
            XCTAssertEqual(f.focusedCell, expected)
        }
        view.updateNow()
        XCTAssertEqual(submits(view), [])
    }

    func testReturnSubmitsOrShakesTheFirstEmptyCell() throws {
        let (w, view) = try make(count: 4, code: "12")
        let f = try field(view)
        f.focus(0)
        key(36, f)
        XCTAssertEqual(submits(view), [])
        XCTAssertEqual(f.focusedCell, 2)
        XCTAssertNotNil(cells(f)[2].animation(forKey: "position"))
        XCTAssertNil(f.animation(forKey: "position"))
        view.runtime.set("code", .string("1234"))
        view.updateNow()
        key(36, f)
        XCTAssertEqual(submits(view), ["1234"])
        w.close()
    }

    func testNonDigitShakesTheCell() throws {
        let (w, view) = try make()
        let f = try field(view)
        f.focus(0)
        key(0, f, "a")
        XCTAssertNotNil(cells(f)[0].animation(forKey: "position"))
        XCTAssertEqual(kinds(view), [])
        w.close()
    }

    func testATypedDigitRisesAndGrowsAndADeletedDigitShrinksAway() throws {
        let (w, view) = try make(count: 4)
        defer { w.close() }
        let f = try field(view)
        f.focus(0)
        digit(7, f)
        let text = try XCTUnwrap(cells(f)[0].sublayers?.first)
        let fade = try XCTUnwrap(text.animation(forKey: "opacity") as? CABasicAnimation)
        XCTAssertEqual(fade.duration, 0.2)
        XCTAssertEqual(fade.timingFunction, CAMediaTimingFunction(name: .easeOut))
        let rise = try XCTUnwrap(text.animation(forKey: "position") as? CABasicAnimation)
        XCTAssertEqual((rise.fromValue as? NSValue)?.pointValue, CGPoint(x: text.position.x, y: text.position.y + 5))
        XCTAssertEqual((rise.toValue as? NSValue)?.pointValue, text.position)
        let grow = try XCTUnwrap(text.animation(forKey: "transform") as? CASpringAnimation)
        XCTAssertEqual([grow.mass, grow.stiffness, grow.damping], [5, 900, 88])
        XCTAssertEqual(grow.duration / Double(grow.speed), 0.2, accuracy: 1e-6)
        XCTAssertEqual(grow.settlingDuration, 0.2, accuracy: 1e-6)
        XCTAssertEqual((grow.fromValue as? NSValue)?.caTransform3DValue.m11 ?? 0, 0.1, accuracy: 1e-9)
        f.focus(0)
        key(51, f)
        let shrink = try XCTUnwrap(text.animation(forKey: "transform") as? CABasicAnimation)
        XCTAssertEqual((shrink.toValue as? NSValue)?.caTransform3DValue.m11 ?? 0, 0.01, accuracy: 1e-9)
        XCTAssertEqual(shrink.duration, 0.2)
        XCTAssertFalse(shrink.isRemovedOnCompletion)
        XCTAssertTrue(text.superlayer === cells(f)[0], "a deleted digit stays until it has faded")
    }

    func testLockedIgnoresKeys() throws {
        let (w, view) = try make(locked: true)
        let f = try field(view)
        f.focus(0)
        digit(5, f)
        key(36, f)
        view.updateNow()
        XCTAssertEqual(slot(view, "code"), .string(""))
        XCTAssertEqual(submits(view), [])
        w.close()
    }

    func testTabLeavesALockedField() throws {
        let doc = try LoomCompiler.compile("""
        VStack { CodeField(count: 4).disabled(true).frame(width: 204, height: 40).id("code"); Button("After") { } }.padding(20)
        """)
        let w = makeWindow(frame: NSRect(x: 0, y: 0, width: 400, height: 200))
        let view = LoomView(document: doc, context: LoomUIContext(theme: .light, localize: { $0 }), frame: NSRect(x: 0, y: 0, width: 400, height: 200), trust: .app)
        w.contentView = view
        view.updateNow()
        let f = try field(view)
        f.focus(0)
        XCTAssertTrue(w.firstResponder === f.responder)
        key(48, f)
        XCTAssertFalse(w.firstResponder === f.responder)
        w.close()
    }

    func testPasteFillsAndSubmitsOnce() throws {
        let (w, view) = try make(count: 5)
        let f = try field(view)
        f.focus(0)
        f.insert([1, 2, 3])
        XCTAssertEqual(f.code, "")
        f.insert([5, 4, 3, 2, 1])
        view.updateNow()
        XCTAssertEqual(slot(view, "code"), .string("54321"))
        XCTAssertEqual(kinds(view), ["paste"])
        XCTAssertEqual(submits(view), ["54321"])
        XCTAssertEqual(f.focusedCell, 4)
        w.close()
    }

    func testPasteTakesTheCodeFromAMessageWithChineseNumerals() throws {
        let (w, view) = try make(count: 5)
        let f = try field(view)
        let pasteboard = fieldPasteboard(self)
        pasteboard.clearContents()
        pasteboard.setString("验证码 12345，一分钟内有效", forType: .string)
        f.focus(0)
        NSApp.sendAction(#selector(NSText.paste(_:)), to: f.responder, from: nil)
        XCTAssertEqual(f.code, "12345")
        w.close()
    }

    private func paste(_ items: [NSPasteboardItem], in field: CodeFieldLayer) {
        let pasteboard = NSPasteboard.withUniqueName()
        LoomHostPasteboard.board = pasteboard
        defer {
            LoomHostPasteboard.board = .general
            pasteboard.releaseGlobally()
        }
        pasteboard.clearContents()
        pasteboard.writeObjects(items)
        field.responder.paste(nil)
    }

    func testPasteTakesTheFirstItemWithDigitsOnlyWhenTheyFillTheCells() throws {
        for (texts, code) in [(["no code", "12345"], "12345"), (["12", "12345"], ""), (["123456"], ""), (["1-2-3-4-5"], "12345"), ([], "")] {
            let (w, view) = try make(count: 5)
            defer { w.close() }
            let f = try field(view)
            f.focus(0)
            paste(texts.map { text in
                let item = NSPasteboardItem()
                item.setString(text, forType: .string)
                return item
            }, in: f)
            XCTAssertEqual(f.code, code, "\(texts)")
            XCTAssertEqual(submits(view), code.isEmpty ? [] : [code], "\(texts)")
        }
    }

    func testTheClipboardIsNotReadForALockedOrBusyCode() throws {
        for state in ["locked", "busy"] {
            let doc = try LoomCompiler.compile("""
            state code = ""
            state locked = false
            state busy = false
            VStack { CodeField(count: 1, code: $code).frame(width: 60, height: 40).disabled(locked).id("code") }.busy(busy)
            """)
            let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
            let window = makeWindow(view)
            defer { window.close() }
            view.updateNow()
            let f = try field(view), reads = PasteboardReads()
            f.focus(0)
            for (shut, count) in [(true, 0), (false, 1)] {
                view.runtime.set(state, .bool(shut))
                view.updateNow()
                let item = NSPasteboardItem()
                item.setDataProvider(reads, forTypes: [.string])
                paste([item], in: f)
                XCTAssertEqual(reads.count, count, state)
                XCTAssertEqual(f.code, shut ? "" : "7", state)
            }
        }
    }

    func testAFinishedCodeIsSentWhenItsOwnChangeShutsTheField() throws {
        for change in ["locked = true", "busy = true", "hidden = true", "shown = false", "code = \"9\""] {
            for secret in [false, true] {
                let doc = try LoomCompiler.compile("""
                state code = ""
                state locked = false
                state busy = false
                state hidden = false
                state shown = true
                state taps = []
                VStack { if shown { VStack { CodeField(count: 2\(secret ? "" : ", code: $code"))\(secret ? ".secretField(\"pin\")" : "").disabled(locked).hidden(hidden).frame(width: 108, height: 40).id("code").onChange { if newValue.kind == "paste" { \(change) } }.onTap { taps = taps + [code] } }.busy(busy) } }
                """)
                let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
                let window = makeWindow(view)
                defer { window.close() }
                view.updateNow()
                var sent: [String] = []
                if secret { view.secretField("pin").onSubmit = { sent.append($0) } }
                let f = try field(view)
                f.focus(0)
                f.insert([4, 2])
                view.updateNow()
                let code = change.contains("9") ? "9" : secret ? "" : "42"
                XCTAssertEqual(slot(view, "taps"), .list([.string(code)]), "\(change) \(secret)")
                XCTAssertEqual(sent, secret ? ["42"] : [], change)
            }
        }
    }

    func testDigitsThatComeWhileThePageDrawsArriveInOrder() throws {
        let images = ImagesAskedWhileDrawing()
        let view = LoomView(document: try LoomCompiler.compile("""
        state code = ""
        state pictured = false
        state submits = []
        VStack { CodeField(count: 4, code: $code).frame(width: 204, height: 40).id("code").onTap { submits = submits + [code] }; if pictured { Image("peer:1").frame(width: 20, height: 20) } }
        """), frame: NSRect(x: 0, y: 0, width: 300, height: 100), images: images)
        let window = makeWindow(view)
        defer { window.close() }
        view.updateNow()
        let f = try field(view)
        var early: String?
        images.asked = {
            f.focus(0)
            self.digit(1, f)
            self.digit(2, f)
            early = f.code
        }
        view.runtime.set("pictured", .bool(true))
        view.updateNow()
        view.rustPage?.flushPendingSync()
        XCTAssertEqual(early, "")
        XCTAssertEqual(f.code, "12")
        view.rustPage?.type([.int(16), .int(-1)])
        digit(3, f)
        digit(4, f)
        XCTAssertEqual(f.code, "1234")
        XCTAssertEqual(submits(view), ["1234"])
    }

    func testASecretCodeIsForgottenWhenItsHostClearsItOrItsFieldGoes() throws {
        for shut in ["", "hidden", "gone"] {
            let doc = try LoomCompiler.compile("""
            state hidden = false
            state gone = false
            VStack { if !gone { CodeField(count: 4).secretField("pin").hidden(hidden).frame(width: 204, height: 40).id("code") } }
            """)
            let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
            let window = makeWindow(view)
            defer { window.close() }
            view.updateNow()
            let f = try field(view)
            f.focus(0)
            digit(1, f)
            digit(2, f)
            XCTAssertEqual(view.secretField("pin").text, "12")
            if shut.isEmpty {
                view.secretField("pin").clear()
                XCTAssertEqual(f.focusedCell, 0)
            } else {
                view.runtime.set(shut, .bool(true))
                view.updateNow()
                XCTAssertEqual(f.code, "", shut)
                view.runtime.set(shut, .bool(false))
                view.updateNow()
            }
            XCTAssertEqual(try field(view).code, "", shut)
            XCTAssertEqual(view.secretField("pin").text, "", shut)
        }
    }

    func testAWindowFreedWithAFocusedCodeKeepsTheCodeOnly() throws {
        let doc = try LoomCompiler.compile("""
        state code = ""
        state count = 0
        VStack { Text("\\(count)"); CodeField(count: 4, code: $code).frame(width: 204, height: 40).id("code") }
        """)
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        weak var freed: NSWindow?
        try autoreleasepool {
            let window = NSWindow(contentRect: view.frame, styleMask: .titled, backing: .buffered, defer: true)
            window.isReleasedWhenClosed = false
            window.contentView?.addSubview(view)
            freed = window
            view.updateNow()
            let f = try field(view)
            f.focus(0)
            digit(1, f)
            view.runtime.set("count", .int(1))
        }
        XCTAssertNil(freed)
        view.updateNow()
        XCTAssertEqual(try field(view).code, "1")
        XCTAssertNil(try field(view).focusedCell)
    }

    func testTheBindingClearsAndFillsTheCells() throws {
        let (w, view) = try make(count: 4, code: "1234")
        let f = try field(view)
        XCTAssertTrue(view.focusField(id: "code"))
        XCTAssertEqual(f.focusedCell, 3)
        view.runtime.set("code", .string(""))
        view.updateNow()
        XCTAssertEqual(f.code, "")
        XCTAssertEqual(f.focusedCell, 0)
        view.runtime.set("code", .string("98"))
        view.updateNow()
        XCTAssertEqual(f.code, "98")
        XCTAssertEqual(f.focusedCell, 2)
        XCTAssertEqual(kinds(view), [])
        w.close()
    }

    func testShakeMovesTheWholeField() throws {
        let (w, view) = try make()
        let f = try field(view)
        view.shake(id: "code", silent: false)
        let a = try XCTUnwrap(f.animation(forKey: "position") as? CABasicAnimation)
        XCTAssertEqual(a.duration, 0.04)
        XCTAssertEqual(a.repeatCount, 4)
        XCTAssertTrue(a.autoreverses)
        view.shake(id: "code", silent: true)
        XCTAssertEqual(f.focusedCell, 0)
        XCTAssertNotNil(cells(f)[0].animation(forKey: "position"))
        w.close()
    }

    func testVoiceOverCells() throws {
        let (w, view) = try make(count: 3, code: "7")
        let f = try field(view)
        let group = f.accessibilityGroup
        XCTAssertEqual(group.accessibilityLabel(), "Code")
        XCTAssertEqual(group.accessibilityRole(), .group)
        XCTAssertEqual(group.accessibilityValue() as? String, "7")
        XCTAssertTrue((view.accessibilityChildren() ?? []).contains { ($0 as AnyObject) === group })
        let children = try XCTUnwrap(group.accessibilityChildren() as? [NSAccessibilityElement])
        XCTAssertEqual(children.count, 3)
        XCTAssertEqual(children[0].accessibilityRole(), .textField)
        XCTAssertEqual(children[0].accessibilityLabel(), "Digit 1 of 3")
        XCTAssertEqual(children[0].accessibilityValue() as? String, "7")
        XCTAssertEqual(children[1].accessibilityValue() as? String, "")
        w.close()
    }

    func windowPoint(_ f: CodeFieldLayer, _ point: CGPoint, _ view: LoomView) -> CGPoint {
        view.convert(view.content.convert(point, from: f), to: nil)
    }

    func testAClickOnACellFocusesItAndAClickBetweenCellsDoesNot() throws {
        let (w, view) = try make(count: 4, code: "12")
        w.setFrameOrigin(NSPoint(x: -10000, y: -10000))
        w.orderFrontRegardless()
        let f = try field(view)
        XCTAssertTrue(view.subviews.isEmpty)
        let gap = CGPoint(x: f.cellFrame(0).maxX + 4, y: f.cellFrame(0).midY)
        click(windowPoint(f, gap, view), w)
        XCTAssertFalse(w.firstResponder === f.responder)
        click(windowPoint(f, CGPoint(x: f.cellFrame(3).midX, y: f.cellFrame(3).midY), view), w)
        XCTAssertTrue(w.firstResponder === f.responder)
        XCTAssertEqual(f.focusedCell, 3)
        XCTAssertTrue(view.focusesCodeField)
        XCTAssertTrue(view.focusesKeyField)
        XCTAssertEqual(view.focusedFieldId, nil)
        click(windowPoint(f, CGPoint(x: f.cellFrame(1).midX, y: f.cellFrame(1).midY), view), w)
        XCTAssertEqual(f.focusedCell, 1)
        let accent = LoomTheme.light.color(nil, default: "accent")
        XCTAssertEqual(cells(f).map { $0.borderColor == accent }, [false, true, false, false])
        XCTAssertTrue(view.acceptsFirstMouse(for: NSEvent.mouseEvent(with: .leftMouseDown, location: windowPoint(f, CGPoint(x: f.cellFrame(0).midX, y: f.cellFrame(0).midY), view), modifierFlags: [], timestamp: 0, windowNumber: w.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
        w.close()
    }

    func testTheFocusedCellTakesPasteAndPassesCommandKeysOn() throws {
        let (w, view) = try make(count: 4)
        let f = try field(view)
        XCTAssertTrue(view.focusField(id: "code"))
        XCTAssertTrue(f.responder.responds(to: #selector(NSText.paste(_:))))
        XCTAssertTrue(f.responder.nextResponder === view)
        key(9, f, "v", modifiers: .command)
        digit(4, f)
        XCTAssertEqual(f.code, "4")
        w.close()
    }

    func testRemovingTheFieldDropsItsFocusAndItsSecretBinding() throws {
        let doc = try LoomCompiler.compile("""
        state shown = true
        VStack { if shown { CodeField(count: 4).secretField("c").frame(width: 204, height: 40).id("code") } }
        """)
        let window = makeWindow(frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        defer { window.close() }
        let view = LoomView(document: doc, frame: NSRect(x: 0, y: 0, width: 300, height: 100))
        window.contentView = view
        view.updateNow()
        let secret = view.secretField("c")
        XCTAssertTrue(secret.isAttached)
        XCTAssertTrue(secret.focus())
        let f = try field(view)
        digit(3, f)
        XCTAssertEqual(secret.text, "3")
        view.runtime.set("shown", .bool(false))
        view.updateNow()
        XCTAssertFalse(window.firstResponder is LoomKeyFieldResponder)
        XCTAssertFalse(secret.isAttached)
        XCTAssertEqual(secret.text, "")
        view.runtime.set("shown", .bool(true))
        view.updateNow()
        XCTAssertTrue(secret.isAttached)
        XCTAssertEqual(secret.text, "")
    }
}
