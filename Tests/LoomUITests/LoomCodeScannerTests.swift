import AppKit
import LoomUI
import XCTest
@testable import LoomTools

final class LoomCodeScannerTests: XCTestCase {
    private func checkEdit(_ original: String, _ keys: String, _ expected: String, language: LoomCodeEditorView.Language = .loom, line: UInt = #line) throws {
        let editor = LoomCodeEditorView(frame: NSRect(x: 0, y: 0, width: 720, height: 480))
        editor.setText(original.replacingOccurrences(of: "|", with: ""), language: language)
        let scroll = try XCTUnwrap(editor.subviews.compactMap { $0 as? NSScrollView }.first)
        let view = try XCTUnwrap(scroll.documentView as? LoomCodeTextView)
        view.setSelectedRange(NSRange(location: (original as NSString).range(of: "|").location, length: 0))
        for key in keys {
            if key == "⌫" {
                view.deleteBackward(nil)
            } else if key == "\n" {
                view.insertNewline(nil)
            } else {
                view.insertText(String(key), replacementRange: NSRange(location: NSNotFound, length: 0))
            }
        }
        XCTAssertEqual(editor.text, expected.replacingOccurrences(of: "|", with: ""), line: line)
        XCTAssertEqual(view.selectedRange(), NSRange(location: (expected as NSString).range(of: "|").location, length: 0), line: line)
    }

    func testEscapedQuotesKeepTheClosingDelimiter() throws {
        try checkEdit(#"Text("Say |")"#, "\\\"Hi\\\"", #"Text("Say \"Hi\"|")"#)
        try checkEdit(#"Text("Say \\\|")"#, "\"", #"Text("Say \\\"|")"#)
        try checkEdit(#"Text("Say \"|")"#, "⌫⌫", #"Text("Say |")"#)
        try checkEdit(#"Text("Say \\|")"#, "\"", #"Text("Say \\"|)"#)
        try checkEdit(#"Text("|")"#, "⌫", "Text(|)")
        try checkEdit(#"{"title":"Say |"}"#, "\\\"", #"{"title":"Say \"|"}"#, language: .json)
    }

    func testBracketEditsInsideTextKeepAdjacentCharacters() throws {
        try checkEdit(#"Text("Nice :|)")"#, ")", #"Text("Nice :)|)")"#)
        try checkEdit(#"Text("Sizes (|)")"#, "⌫", #"Text("Sizes |)")"#)
        try checkEdit("Text(\"\"\"\r\n    |\n\"\"\")", "}", "Text(\"\"\"\r\n    }|\n\"\"\")")
        try checkEdit("Text(\"first\n| next\")", "[", "Text(\"first\n[| next\")")
        try checkEdit(#"Text("Total \(trim("a [|]"))")"#, "⌫", #"Text("Total \(trim("a |]"))")"#)
        try checkEdit(#"{"🌿{|}":"x"}"#, "⌫", #"{"🌿|}":"x"}"#, language: .json)
        try checkEdit(#"{"key":"|]"}"#, "]", #"{"key":"]|]"}"#, language: .json)
        try checkEdit("/* x (|) */", "⌫", "/* x |) */")
        try checkEdit("// | x", "{", "// {| x")
    }

    func testPlainTextAndIncompleteJSONKeepTheirPairingRules() throws {
        try checkEdit("https://example.test (|)", "⌫", "https://example.test |", language: .plain)
        try checkEdit("https://example.test |", "(", "https://example.test (|)", language: .plain)
        try checkEdit("{\"title\":\"draft\n,\"items\":[|]}", "]", "{\"title\":\"draft\n,\"items\":[]|}", language: .json)
        try checkEdit("Text(\"|\"\"raw\"\"\")", "⌫", "Text(|\"\"raw\"\"\")")
    }

    func testRawQuotesOnlySkipTheClosingDelimiter() throws {
        try checkEdit("Text(\"\"\"hello|\"\"\")", "\"\"\"", "Text(\"\"\"hello\"\"\"|)")
        try checkEdit("Text(\"\"\"one\ntwo|\"\"\")", "\"\"\"", "Text(\"\"\"one\ntwo\"\"\"|)")
        try checkEdit("Text(\"\"\"|\"left\"\"\")", "\"", "Text(\"\"\"\"|\"left\"\"\")")
    }

    func testReturnPreservesLocalCRLFAndCaret() throws {
        try checkEdit("  VStack {|}\r\nText()", "\n", "  VStack {\r\n      |\r\n  }\r\nText()")
        try checkEdit("Text(\"🌿\")\r\n  Text()|", "\n", "Text(\"🌿\")\r\n  Text()\r\n  |")
        try checkEdit("Text()\r\n|", "\n", "Text()\r\n\r\n|")
        try checkEdit("Text()\r\nVStack {|}\n", "\n", "Text()\r\nVStack {\n    |\n}\n")
    }

    func testReturnOnlyExpandsBracketsInCode() throws {
        try checkEdit("Text(\"\"\"Some {|} text\"\"\")", "\n", "Text(\"\"\"Some {\n|} text\"\"\")")
        try checkEdit("  /* (|) */", "\n", "  /* (\n  |) */")
        try checkEdit("VStack {|}", "\n", "VStack {\n    |\n}")
        try checkEdit("  [|]", "\n", "  [\n      |\n  ]", language: .json)
    }

    func testInterpolationAndCodeKeepStructuralPairs() throws {
        try checkEdit(#"Text("Total: \(round(|))")"#, ")", #"Text("Total: \(round()|)")"#)
        try checkEdit(#"Text("Total: \(round(|))")"#, "⌫", #"Text("Total: \(round|)")"#)
        try checkEdit("/* \" */ Text(|)", "(", "/* \" */ Text((|))")
        try checkEdit("Text(|)", "⌫", "Text|")
        try checkEdit("[|]", "]", "[]|", language: .json)
    }

    func testBracketMatchingSkipsLoomStringsAndCommentsAndTracksEdits() throws {
        let source = #"""
        VStack {
            Text("🧭 )")
            /* } */
            Text("[")
        }
        """#
        let view = try codeEditor(source).code
        let text = source as NSString
        let blockOpen = text.range(of: "{").location
        let blockClose = text.range(of: "}", options: .backwards).location
        let callOpen = text.range(of: "(").location
        let literalClose = text.range(of: ")").location
        let callClose = text.range(of: ")", options: [], range: NSRange(location: literalClose + 1, length: text.length - literalClose - 1)).location
        func match(at location: Int) -> [Int]? {
            view.setSelectedRange(NSRange(location: location, length: 0))
            return view.findMatchingBrackets().map { [$0.0, $0.1] }
        }

        XCTAssertEqual(match(at: blockOpen), [blockOpen, blockClose])
        XCTAssertEqual(match(at: blockClose + 1), [blockOpen, blockClose])
        XCTAssertEqual(match(at: callOpen), [callOpen, callClose])
        XCTAssertNil(match(at: literalClose))
        XCTAssertNil(match(at: text.range(of: "/* }").location + 3))

        view.insertText(" ", replacementRange: NSRange(location: literalClose, length: 1))
        XCTAssertEqual(match(at: callOpen), [callOpen, callClose])
        view.insertText(")", replacementRange: NSRange(location: literalClose, length: 1))
        XCTAssertNil(match(at: literalClose))
    }

    func testAJumpSelectsTheDeclarationInTheDocument() throws {
        let source = "state title = 1\nVStack { Text(title) }", text = source as NSString
        let code = try codeEditor(source).code
        XCTAssertFalse(code.jumpAt(offset: text.range(of: "VStack").location + 1))
        XCTAssertEqual(code.selectedRange().length, 0)
        XCTAssertTrue(code.jumpAt(offset: text.range(of: "title)").location + 1))
        XCTAssertEqual(text.substring(with: code.selectedRange()), "title")
        XCTAssertLessThan(code.selectedRange().location, text.range(of: "VStack").location)
    }

    func testBracketMatchingSkipsBracketsInJSONKeysAndValues() throws {
        let source = #"{"}": ["]"]}"#
        let editor = LoomCodeEditorView(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
        editor.setText(source, language: .json)
        let scroll = try XCTUnwrap(editor.subviews.compactMap { $0 as? NSScrollView }.first)
        let view = try XCTUnwrap(scroll.documentView as? LoomCodeTextView)
        let text = source as NSString
        let arrayOpen = text.range(of: "[").location
        let arrayClose = text.range(of: "]", options: .backwards).location
        view.setSelectedRange(NSRange(location: 0, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [0, text.length - 1])
        view.setSelectedRange(NSRange(location: arrayOpen, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [arrayOpen, arrayClose])
    }

    func testBracketScanLimitIsSymmetricInUTF16() {
        let view = LoomCodeTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 100))
        for distance in 4095...4097 {
            view.string = "{🌿" + String(repeating: " ", count: distance - 3) + "}"
            for caret in [0, distance + 1] {
                view.setSelectedRange(NSRange(location: caret, length: 0))
                let match = view.findMatchingBrackets().map { [$0.0, $0.1] }
                XCTAssertEqual(match, distance <= 4096 ? [0, distance] : nil, "distance \(distance), caret \(caret)")
            }
        }
    }

    func testBracketMatchingHandlesNestingBoundariesAndNonMatches() {
        let view = LoomCodeTextView(frame: NSRect(x: 0, y: 0, width: 200, height: 100))
        view.string = "VStack { HStack([1, 2]) }"

        view.setSelectedRange(NSRange(location: 7, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [7, 24])

        view.setSelectedRange(NSRange(location: 25, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [7, 24])

        view.setSelectedRange(NSRange(location: 16, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [15, 22])

        view.setSelectedRange(NSRange(location: 17, length: 0))
        XCTAssertEqual(view.findMatchingBrackets().map { [$0.0, $0.1] }, [16, 21])

        view.setSelectedRange(NSRange(location: 0, length: 0))
        XCTAssertNil(view.findMatchingBrackets())

        view.setSelectedRange(NSRange(location: 7, length: 1))
        XCTAssertNil(view.findMatchingBrackets())

        view.string = "((("
        view.setSelectedRange(NSRange(location: 0, length: 0))
        XCTAssertNil(view.findMatchingBrackets())
    }
}
