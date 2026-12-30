import Foundation
@testable import LoomCore
import XCTest

final class SingleLineTests: XCTestCase {
    func testLinesAreJoinedWithOneSpace() {
        XCTAssertNil(LoomSingleLine.joined("one line"))
        XCTAssertEqual(LoomSingleLine.joined("a\nb\r\n\nc\u{2028}"), "a b c")
        XCTAssertEqual(LoomSingleLine.joined("\n"), "")
    }

    func testAFlattenedEditorKeepsItsSelectionOnTheSameWords() throws {
        XCTAssertNil(LoomSingleLineText("one two", selection: NSRange(location: 0, length: 3)))
        let line = try XCTUnwrap(LoomSingleLineText("one\r\n👍two\nthree", selection: NSRange(location: 5, length: 5)))
        XCTAssertEqual(line.text, "one 👍two three")
        XCTAssertEqual((line.text as NSString).substring(with: line.selection), "👍two")
        XCTAssertEqual(LoomSingleLineText("a\n", selection: NSRange(location: 2, length: 0))?.selection, NSRange(location: 2, length: 0))
    }

    func testTheEditorIsAsWideAsItsViewportOrItsText() {
        XCTAssertEqual(LoomSingleLine.editorSize(text: CGSize(width: 30, height: 16), viewport: CGSize(width: 100, height: 20)), CGSize(width: 100, height: 16))
        XCTAssertEqual(LoomSingleLine.editorSize(text: CGSize(width: 95, height: 16), viewport: CGSize(width: 100, height: 20)), CGSize(width: 105, height: 16))
    }
}
