import AppKit
import LoomUI
import XCTest
@testable import LoomTools

final class EditorMultilineHighlightTests: XCTestCase {
    func testEditingMultilineContentKeepsFullSourceHighlight() throws {
        let source = #"""
        VStack {
          Text("Prefix")
          /*
          Comment body
          */
          Text("""
          String body
          """)
          Text("Normal")
        }
        """#.replacingOccurrences(of: "\n", with: "\r\n")
        let (editor, code) = try codeEditor(source)
        let storage = try XCTUnwrap(code.textStorage)
        func color(_ kind: LoomCodeToken.Kind) -> NSColor { LoomCodeEditorView.color(kind, dark: code.isDarkAppearance) }

        for (old, new, expected) in [
            ("Prefix", String(repeating: "🌿", count: 40), color(.string)),
            ("Comment body", "Text(123)", color(.comment)),
            ("String body", "Text(456)", color(.string)),
            ("Normal", "Control", color(.string)),
        ] {
            let range = (editor.text as NSString).range(of: old)
            XCTAssertNotEqual(range.location, NSNotFound)
            code.insertText(new, replacementRange: range)
            XCTAssertEqual(storage.attribute(.foregroundColor, at: range.location, effectiveRange: nil) as? NSColor, expected, old)
            XCTAssertEqual(storage, try codeEditor(editor.text).code.textStorage)
        }
    }

    func testMultilineEditsMatchFreshColorsBracketMasksAndLineOffsets() throws {
        func check(_ source: String, _ changes: [(String, String)], checkEach: Bool = true) throws {
            let (editor, code) = try codeEditor(source)
            for (index, change) in changes.enumerated() {
                let edit = (editor.text as NSString).range(of: change.0)
                guard edit.location != NSNotFound else { return XCTFail(change.0) }
                code.insertText(change.1, replacementRange: edit)
                guard checkEach || index == changes.count - 1 else { continue }
                let fresh = try codeEditor(editor.text).code
                XCTAssertEqual(code.textStorage, fresh.textStorage, change.0)
                XCTAssertEqual(code.lineIndex.starts, fresh.lineIndex.starts, change.0)
                XCTAssertEqual(code.lineIndex.totalLength, fresh.lineIndex.totalLength, change.0)
            }
        }

        let blocks = #"""
        /* Notes
        old note
        *gap/
        */
        Text("""
        row one
        row two
        ""gap"
        """)
        Text("Tail")
        Text("unfinished
        """#
        for separator in ["\n", "\r\n"] {
            try check(blocks.replacingOccurrences(of: "\n", with: separator), [
                ("old note", "🌿 (1)"), ("row one", "🎨 [e\u{301}]"), ("row two", "short"),
                ("🌿 (1)", "A\(separator)B"), ("short", "Text(3)"), ("Tail", "Next"),
                ("gap", ""), ("gap", "")
            ])
        }
        try check("¿\n/* start\u{2028}middle\u{2028}tail */\nText(2)", [("middle", "A\nB")])
        try check("Text(1)\n/* start\nmiddle\ntail */\nText(2)", [("Text(1)", "¿"), ("middle", "Text(3)")], checkEach: false)
    }
}
