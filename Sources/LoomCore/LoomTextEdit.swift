import CLoomBridge
import LoomBridge
public struct LoomTextEdit: Equatable, Sendable {
    public enum EditKind: Sendable { case typing, deleting, other }

    public enum Action: UInt32 {
        case select = 1, reset, type, erase, replace, drop, mark, compose, unmark, cancel, delete, undo, redo
        case beginSession, beginBatch, endBatch, resetText, setSelection, setComposingText, commitText, setRegion, replaceText
        case deleteAroundComposition, deleteAroundSelection, deleteCodePoints, finishComposition, endSession, revertEdit, redoEdit
    }

    public static func linesPerPage(height: Double, lineHeight: Double) -> Int {
        let rows = Int(exactly: (height / max(1, lineHeight)).rounded(.down)) ?? 1
        return max(2, rows) - 1
    }

    public private(set) var text: String
    public private(set) var anchor: Int
    public private(set) var caret: Int
    public private(set) var marked: Range<Int>?
    public var limit: Int
    public var multiline: Bool
    public var allow = ""
    private var editor: LoomBridgeObject?
    private(set) var state = LoomFieldOutput()

    public static func == (lhs: Self, rhs: Self) -> Bool { equal(lhs, rhs, full: false) }

    static func equal(_ lhs: Self, _ rhs: Self, full: Bool) -> Bool {
        if full && (lhs.state.session != rhs.state.session || lhs.state.commits != rhs.state.commits || lhs.state.batch != rhs.state.batch) { return false }
        guard lhs.limit == rhs.limit, lhs.allow == rhs.allow, lhs.multiline == rhs.multiline,
              lhs.anchor == rhs.anchor, lhs.caret == rhs.caret, lhs.text.utf8.elementsEqual(rhs.text.utf8) else { return false }
        guard let a = lhs.editor, let b = rhs.editor else {
            let held = lhs.editor == nil ? rhs : lhs
            return !held.revertible && !held.canRedo && !held.isTyping && !held.isDeleting && held.state.batch == 0
        }
        return a === b || a.use { first in b.use { loom_field_edit_equal(first, $0, full) } }
    }

    package func withEditor<T>(_ run: (UInt64, [UInt8]) -> T) -> T {
        guard let editor else { return run(0, Array(text.utf8)) }
        return editor.use { run($0, []) }
    }

    mutating func attach(_ session: UInt64) { state.session = session }

    mutating func assign(_ value: Self) {
        if editor === value.editor && state.session == value.state.session { self = value; return }
        let bytes = value.editor == nil ? Array(value.text.utf8) : []
        let opened = withExtendedLifetime((self, value)) {
            loom_field_edit_open(value.editor?.id ?? 0, bytes, bytes.count, state.session, editor?.id ?? 0)
        }
        guard let copy = try? LoomBridgeObject(opened) else { return }
        var replacement = value
        replacement.editor = copy
        (replacement.state.session, replacement.state.commits, replacement.state.batch) = (state.session, state.commits, state.batch)
        self = replacement
    }

    public init(_ text: String = "", limit: Int = 0, multiline: Bool = false) {
        self.text = text
        self.limit = limit
        self.multiline = multiline
        caret = text.utf16.count
        anchor = caret
    }

    public var length: Int { text.utf16.count }
    public var selection: Range<Int> { min(anchor, caret)..<max(anchor, caret) }
    public var selected: String { self[selection] }
    public var isTyping: Bool { state.typing }
    public var isDeleting: Bool { state.deleting }
    public var undoDepth: Int { state.undo }

    public subscript(range: Range<Int>) -> String {
        let range = snapped(range)
        return String(text[index(range.lowerBound)..<index(range.upperBound)])
    }

    private func index(_ offset: Int) -> String.Index {
        let at = text.utf16.index(text.startIndex, offsetBy: max(0, min(length, offset)))
        return at.samePosition(in: text.unicodeScalars) ?? text.unicodeScalars.index(before: text.unicodeScalars.index(after: at))
    }

    public func snapped(_ offset: Int) -> Int { index(offset).utf16Offset(in: text) }

    public func snapped(_ range: Range<Int>) -> Range<Int> {
        let start = snapped(range.lowerBound)
        return start..<max(start, snapped(range.upperBound))
    }

    public func bytes(before offset: Int) -> Int { text[..<index(offset)].utf8.count }

    public func offset(byte: Int) -> Int {
        let at = text.utf8.index(text.startIndex, offsetBy: max(0, min(text.utf8.count, byte)))
        return (at.samePosition(in: text.unicodeScalars) ?? text.unicodeScalars.index(before: text.unicodeScalars.index(after: at))).utf16Offset(in: text)
    }

    public func characters(before offset: Int) -> Int { boundary(.index, offset)?.lowerBound ?? 0 }
    public func offset(character: Int) -> Int { boundary(.offset, character)?.lowerBound ?? 0 }
    public func character(at offset: Int) -> Int { boundary(.character, offset)?.lowerBound ?? 0 }
    public func before(_ offset: Int) -> Int { boundary(.before, offset)?.lowerBound ?? 0 }

    public static func unitsKept(erasing character: String) -> Int {
        Array(character.utf16).lastIndex { 0x530..<0x1950 ~= $0 && !(0x1100..<0x1200 ~= $0) || $0 == 0x200C } ?? 0
    }

    public func erased(before offset: Int) -> Int { boundary(.erase, offset)?.lowerBound ?? 0 }
    public func after(_ offset: Int) -> Int { boundary(.after, offset)?.lowerBound ?? length }

    public func pasted(_ text: String) -> String {
        guard !multiline, let line = LoomSingleLine.joined(text), !line.isEmpty else { return text }
        return line
    }

    public func word(from offset: Int, forward: Bool) -> Int {
        boundary(.step, offset, forward: forward)?.lowerBound ?? offset
    }

    public func word(at offset: Int) -> Range<Int> { boundary(.word, offset) ?? 0..<0 }

    @discardableResult
    mutating func send(_ action: Action, _ raw: String = "", start: Int = 0, end: Int = -1, position: Int = 0, count: Int = -1, pairs: [Int] = [], session: UInt64? = nil) -> LoomFieldOutput {
        if editor == nil || !isKnownUniquelyReferenced(&editor) {
            let initial = editor == nil ? Array(text.utf8) : []
            let opened = loom_field_edit_open(editor?.id ?? 0, initial, initial.count, state.session, .max)
            guard let copy = try? LoomBridgeObject(opened) else { return Self.failure }
            editor = copy
        }
        guard let editor else { return Self.failure }
        let input = LoomFieldInput(action: action.rawValue, multiline: multiline, checked: session != nil, session: session ?? 0, limit: max(0, limit),
                                   start: Int64(start), end: Int64(end), position: Int64(position), count: Int64(count))
        let bytes = Array(raw.utf8), rules = Array(allow.utf8)
        var next = editor.use { loom_field_edit($0, input, bytes, bytes.count, rules, rules.count, pairs, pairs.count) }
        guard next.text.state == LOOM_BRIDGE_DONE else { return Self.failure }
        if next.text.id != 0 {
            guard let bytes = try? next.text.bytes() else { return Self.failure }
            text = String(decoding: bytes, as: UTF8.self)
            next.text = LoomBridgeAnswer()
        }
        (state, anchor, caret, marked) = (next, next.anchor, next.caret, next.start < 0 ? nil : next.start..<next.end)
        return next
    }

    private static var failure: LoomFieldOutput {
        var result = LoomFieldOutput()
        result.rejected = true
        return result
    }

    public mutating func place(_ offset: Int, extending: Bool = false) {
        send(.select, start: extending ? anchor : offset, end: offset)
    }

    public mutating func select(_ range: Range<Int>, reversed: Bool = false) {
        send(.select, start: reversed ? range.upperBound : range.lowerBound, end: reversed ? range.lowerBound : range.upperBound)
    }

    public mutating func reset(_ value: String) { send(.reset, value) }

    public var committedText: String {
        guard marked != nil, let editor, let bytes = try? editor.use(loom_field_edit_committed).bytes() else { return text }
        return String(decoding: bytes, as: UTF8.self)
    }

    @discardableResult
    public mutating func replace(_ range: Range<Int>? = nil, with raw: String, as kind: EditKind = .other) -> Bool {
        send(kind == .typing ? .type : kind == .deleting ? .erase : .replace, raw, start: range?.lowerBound ?? 0, end: range.map { max(0, $0.upperBound) } ?? -1).accepted
    }

    @discardableResult
    public mutating func drop(_ text: String, at offset: Int, moving source: Range<Int>? = nil) -> Bool {
        send(.drop, text, start: source?.lowerBound ?? 0, end: source.map { max(0, $0.upperBound) } ?? -1, position: offset).accepted
    }

    public mutating func mark(_ range: Range<Int>? = nil, with raw: String, selected: Range<Int>? = nil) {
        send(.mark, raw, start: range?.lowerBound ?? 0, end: range.map { max(0, $0.upperBound) } ?? -1, position: selected?.lowerBound ?? 0, count: selected.map { max(0, $0.upperBound) } ?? -1)
    }

    public mutating func compose(_ range: Range<Int>) { send(.compose, start: range.lowerBound, end: range.upperBound) }
    public mutating func unmark() { send(.unmark) }
    public mutating func cancel() { send(.cancel) }
    public mutating func delete(_ ranges: [Range<Int>]) { send(.delete, pairs: ranges.flatMap { [max(0, $0.lowerBound), max(0, $0.upperBound)] }) }
    public var revertible: Bool { state.revertible }
    public var canRedo: Bool { state.redo }
    public mutating func revert() { send(.undo) }
    public mutating func redo() { send(.redo) }
}

public struct LoomFieldTextRuns: Equatable, Sendable {
    public struct Run: Equatable, Sendable {
        public let line: Int
        public let joinsPrevious: Bool
        public fileprivate(set) var isBackwards: Bool
        public fileprivate(set) var bytes: Range<Int>
        public fileprivate(set) var characters: [UInt8] = []
        public fileprivate(set) var words: [UInt8] = []
        public fileprivate(set) var endsWithBreak = false
        fileprivate let offset: Int
        fileprivate var units: [UInt8] = []

        fileprivate func offset(before character: Int) -> Int { units.prefix(max(0, character)).reduce(offset) { $0 + Int($1) } }

        fileprivate func holds(_ caret: Int) -> Bool {
            let end = offset(before: units.count)
            return offset <= caret && (caret < end || caret == end && !endsWithBreak)
        }
    }

    public struct Position: Equatable, Sendable {
        public let run: Int
        public let character: Int

        public init(run: Int, character: Int) {
            self.run = run
            self.character = character
        }
    }

    public static let longestRun = Int(UInt8.max)

    public let runs: [Run]

    public init(_ text: String, lineStarts: [Int], isBackwards: ((_ line: Int, _ bytes: Range<Int>) -> Bool)? = nil) {
        var backwards: [Int64] = []
        if let isBackwards {
            var line = 0, byte = 0
            for scalar in text.unicodeScalars {
                while line + 1 < lineStarts.count, lineStarts[line + 1] <= byte { line += 1 }
                let end = byte + UTF8.width(scalar)
                if isBackwards(line, byte..<end) { backwards.append(Int64(byte)) }
                byte = end
            }
        }
        let starts = lineStarts.map(Int64.init)
        let answer = loom_field_text_runs(text, text.utf8.count, starts, starts.count, backwards, backwards.count)
        runs = (try? answer.bytes()).flatMap { Self.decode(LoomRustReader($0)) } ?? [
            Run(line: 0, joinsPrevious: false, isBackwards: false, bytes: 0..<0, offset: 0)
        ]
    }

    package init?(reading input: inout LoomRustReader) {
        guard let n = input.count(), let part = input.slice(n), let result = Self.decode(part) else { return nil }
        runs = result
    }

    private static func decode(_ input: LoomRustReader) -> [Run]? {
        var r = input, runs: [Run] = []
        while !r.isAtEnd {
            guard let line = r.count(), let start = r.count(), let end = r.count(), start <= end, let offset = r.count(), let flags = r.count(),
                  let n = r.count(), n <= longestRun, let m = r.count(), m <= n, let characters = r.take(n), let units = r.take(n), let words = r.take(m) else { return nil }
            runs.append(Run(line: line, joinsPrevious: flags & 1 != 0, isBackwards: flags & 2 != 0, bytes: start..<end, characters: characters,
                            words: words, endsWithBreak: flags & 4 != 0, offset: offset, units: units))
        }
        return runs.isEmpty ? nil : runs
    }

    public func position(of offset: Int, line: Int? = nil) -> Position {
        let index = runs.lastIndex { $0.line == line && $0.holds(offset) } ?? runs.lastIndex { $0.offset <= offset } ?? 0
        var end = runs[index].offset
        let character = runs[index].units.prefix { unit in
            end += Int(unit)
            return end <= offset
        }.count
        return Position(run: index, character: character)
    }

    public func offsets(in run: Int) -> [Int] {
        guard runs.indices.contains(run) else { return [] }
        return runs[run].units.reduce(into: [runs[run].offset]) { $0.append($0[$0.count - 1] + Int($1)) }
    }

    public func offset(of position: Position) -> (offset: Int, line: Int)? {
        guard runs.indices.contains(position.run) else { return nil }
        let run = runs[position.run]
        return (run.offset(before: position.character), run.line)
    }
}
