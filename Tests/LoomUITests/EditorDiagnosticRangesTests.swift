import AppKit
import LoomCompiler
@testable import LoomTools
@_spi(LoomTools) import LoomUI
import XCTest

final class EditorDiagnosticRangesTests: XCTestCase {
    func testBatchRangesMatchIndividualRangesForMixedLineEndings() {
        let source = "\nCafé 👩🏽‍🚀\r\nText(\"é\")\n\nstate name = \"e\u{301}\"\n"
        let locations: [(line: Int, column: Int)] = [(6, 8), (2, 6), (0, 0), (3, 1), (12, 1), (2, 1), (4, 3), (3, -1), (1, 1)]
        let expected = locations.map { LoomSyntax.range(source, line: $0.line, column: $0.column) }
        XCTAssertEqual(LoomSyntax.diagnosticRanges(source, locations: locations), expected)
    }

    func testEmbeddedEditorPreservesRangesAndGutterSeverity() throws {
        _ = NSApplication.shared
        let editor = LoomCodeEditorView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
        let scroll = try XCTUnwrap(editor.subviews.compactMap { $0 as? NSScrollView }.first)
        let view = try XCTUnwrap(scroll.documentView as? LoomCodeTextView)
        let ruler = try XCTUnwrap(scroll.verticalRulerView as? LineNumberRuler)
        let source = "VStack {\r\n  Text(\"👩🏽‍💻 Cafe\u{301}\")\n}\n"
        editor.setText(source, language: .loom)
        let diagnostics = [
            LoomCodeDiagnostic(line: 3, column: 0, message: "Warning", isError: false),
            LoomCodeDiagnostic(line: 0, column: 1, message: "Global"),
            LoomCodeDiagnostic(line: 2, column: 9, message: "First error"),
            LoomCodeDiagnostic(line: 2, column: 3, message: "Another warning", isError: false),
            LoomCodeDiagnostic(line: 8, column: 1, message: "Past end"),
        ]
        editor.setDiagnostics(diagnostics)
        let expected = diagnostics.filter { $0.line > 0 }.map { item in
            let range = LoomSyntax.range(source, line: item.line, column: max(1, item.column))
            return CodeDiagnosticMark(line: item.line, column: item.column, range: range, message: item.message, isError: item.isError, hasQuickFix: false)
        }
        XCTAssertEqual(view.diagnosticMarks, expected)
        XCTAssertEqual(ruler.errorLine, 2)
        XCTAssertEqual(ruler.diagnosticLines, [2: true, 3: false, 8: true])
        editor.setDiagnostics([diagnostics[1]])
        XCTAssertTrue(view.diagnosticMarks.isEmpty)
        XCTAssertNil(ruler.errorLine)
        XCTAssertTrue(ruler.diagnosticLines.isEmpty)
    }
}
