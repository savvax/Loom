import CLoomBridge
import Foundation

public enum LoomUTF16Boundary: Equatable, Hashable, Sendable {
    case down
    case up
}

public struct LoomUTF16Range: Equatable, Hashable, Sendable {
    public var start: Int
    public var end: Int

    public init(start: Int, end: Int) {
        let a = max(0, start)
        let b = max(0, end)
        self.start = min(a, b)
        self.end = max(a, b)
    }
}

public struct LoomFieldEditResult: Equatable, Hashable, Sendable {
    public var textChanged: Bool
    public var selectionChanged: Bool
    public var markedChanged: Bool
    public var committed: Bool
    public var rejected: Bool

    public init(
        textChanged: Bool = false,
        selectionChanged: Bool = false,
        markedChanged: Bool = false,
        committed: Bool = false,
        rejected: Bool = false
    ) {
        self.textChanged = textChanged
        self.selectionChanged = selectionChanged
        self.markedChanged = markedChanged
        self.committed = committed
        self.rejected = rejected
    }

    public var anyChange: Bool { textChanged || selectionChanged || markedChanged || committed }
}

public struct LoomFieldEditor: Equatable, Sendable {
    private var contents: LoomTextEdit
    public var edit: LoomTextEdit {
        get { contents }
        set { contents.assign(newValue) }
        _modify { yield &contents }
    }

    public static func == (lhs: Self, rhs: Self) -> Bool { LoomTextEdit.equal(lhs.edit, rhs.edit, full: true) }
    public var sessionID: UInt64 { edit.state.session }
    public var commitCount: Int { Int(clamping: edit.state.commits) }
    public var batchDepth: Int { edit.state.batch }

    public init(text: String = "", multiline: Bool = false, limit: Int = 0, sessionID: UInt64 = 0) {
        contents = LoomTextEdit(text, limit: max(0, limit), multiline: multiline)
        edit.attach(sessionID)
    }

    public var text: String { edit.text }
    public var limit: Int { edit.limit }
    public var anchor: Int { edit.characters(before: edit.anchor) }
    public var caret: Int { edit.characters(before: edit.caret) }
    public var selection: Range<Int> { characters(edit.selection) }
    public var marked: Range<Int>? { edit.marked.map(characters) }
    public var selectedText: String { edit.selected }
    public var markedText: String? { edit.marked.map { edit[$0] } }
    public var utf16Count: Int { edit.length }
    public var utf16Selection: LoomUTF16Range { Self.units(edit.selection) }
    public var utf16Marked: LoomUTF16Range? { edit.marked.map(Self.units) }

    private static func units(_ range: Range<Int>) -> LoomUTF16Range { LoomUTF16Range(start: range.lowerBound, end: range.upperBound) }

    private func characters(_ range: Range<Int>) -> Range<Int> { edit.characters(before: range.lowerBound)..<edit.characters(before: range.upperBound) }

    public func utf16Offset(forCharacter index: Int) -> Int { edit.offset(character: index) }

    public func characterIndex(forUTF16 offset: Int, rounding: LoomUTF16Boundary = .down) -> Int {
        let offset = max(0, min(edit.length, offset)), index = edit.characters(before: offset)
        let past = offset - edit.offset(character: index)
        guard past > 0 else { return index }
        switch rounding {
        case .down: return index
        case .up: return index + 1
        }
    }

    private func unit(_ offset: Int, _ rounding: LoomUTF16Boundary) -> Int { edit.offset(character: characterIndex(forUTF16: offset, rounding: rounding)) }

    public mutating func beginSession(_ id: UInt64) { edit.send(.beginSession, session: id) }

    @discardableResult
    public mutating func event(_ action: LoomTextEdit.Action, _ text: String = "", start: Int = 0, end: Int = 0, cursor: Int = 0, session: UInt64? = nil) -> LoomFieldEditResult {
        let result = edit.send(action, text, start: start, end: end, position: cursor, session: session)
        return LoomFieldEditResult(textChanged: result.changed, selectionChanged: result.selected, markedChanged: result.marked, committed: result.committed, rejected: result.rejected)
    }

    public func textBeforeCursor(maxUTF16: Int) -> String {
        let end = edit.selection.lowerBound
        return maxUTF16 > 0 ? edit[min(end, unit(end - maxUTF16, .up))..<end] : ""
    }

    public func textAfterCursor(maxUTF16: Int) -> String {
        let start = edit.selection.upperBound
        return maxUTF16 > 0 ? edit[start..<max(start, unit(start + min(edit.length, maxUTF16), .down))] : ""
    }
}
