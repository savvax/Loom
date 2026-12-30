import AppKit
import LoomUI
import XCTest
@testable import LoomTools

final class EditorLineIndexTests: XCTestCase {
    func testRealEditsKeepUTF16LineOffsetsInSync() throws {
        let source = "VStack {\r\n  Text(\"👩🏽‍💻abc\")\r\n  Text(\"Other\")\n}\n"
        let (editor, code) = try codeEditor(source)

        for (old, new) in [("abc", "a"), ("👩🏽‍💻", "é"), ("Other", "abc"), ("\r\n", ""),
                           ("abc", "abc\r\nnew"), ("}\n", "}")] {
            let range = (editor.text as NSString).range(of: old)
            XCTAssertNotEqual(range.location, NSNotFound)
            code.insertText(new, replacementRange: range)
            var fresh = LineOffsetIndex()
            fresh.rebuild(editor.text)
            XCTAssertEqual(code.lineIndex.starts, fresh.starts)
            XCTAssertEqual(code.lineIndex.totalLength, fresh.totalLength)
        }
    }
}
