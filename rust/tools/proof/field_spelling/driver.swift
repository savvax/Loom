import Foundation

struct LoomRect {
    init(x _: Double, y _: Double, width _: Double, height _: Double) {}
}

struct LoomTextEdit {
    var text = "", selection = 0..<0, marked: Range<Int>?, isTyping = false
    var caret: Int { selection.upperBound }
}

final class LoomSpellingChecker {
    struct Check {
        let checked: Range<Int>
        let misspellings: [Range<Int>]
        let typed: Range<Int>?
    }

    var revision = 0

    func check(_ letters: [UInt16], in range: Range<Int>, typingAt caret: Int?, mostLetters: Int, longestTurn _: UInt64) -> Check {
        func surroundings(_ range: Range<Int>) -> Range<Int> {
            var start = range.lowerBound, end = range.upperBound
            while start > 0, letters[start - 1] != 0x20 { start -= 1 }
            while end < letters.count, letters[end] != 0x20 { end += 1 }
            return start..<end
        }
        var checked = surroundings(range)
        if checked.count > mostLetters {
            let cut = checked.lowerBound + mostLetters
            checked = checked.lowerBound..<surroundings(cut..<cut).upperBound
        }
        let words = letters[checked].split(separator: 0x20).filter { $0.count > 1 }.map { $0.startIndex..<$0.endIndex }
        let typed = caret.flatMap { caret in words.first { $0.lowerBound <= caret && caret <= $0.upperBound } }
        return Check(checked: checked, misspellings: words.filter { $0 != typed && ($0.count + revision) % 3 == 1 }, typed: typed)
    }
}

var state: UInt64 = 4622
func next(_ limit: Int) -> Int {
    state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
    return Int((state >> 33) % UInt64(limit))
}

for _ in 0..<24 {
    let checker = LoomSpellingChecker()
    var spelling = FieldSpelling(), edit = LoomTextEdit(), letters: [UInt16] = []
    print("field")
    for _ in 0..<40 {
        edit.isTyping = false
        if next(4) > 0 {
            let start = next(letters.count + 1), end = next(3) > 0 ? start : min(letters.count, start + next(9))
            let new = (0..<[0, 1, 1, 1, 2, 7][next(6)]).map { _ in next(4) == 0 ? UInt16(0x20) : UInt16(0x61 + next(26)) }
            letters.replaceSubrange(start..<end, with: new)
            edit.selection = start + new.count..<start + new.count
            edit.isTyping = next(3) > 0
        } else {
            let start = next(letters.count + 1), end = next(4) > 0 ? start : min(letters.count, start + next(5))
            edit.selection = start..<end
        }
        edit.text = String(decoding: letters, as: UTF16.self)
        edit.marked = next(7) == 0 ? edit.selection : nil
        if next(30) == 0 { checker.revision += 1 }
        let isLeft = next(6) == 0, from = next(letters.count + 1), seen = next(3) > 0 ? 0..<100 : from..<from + next(12)
        spelling.update(edit, checker, seen: seen, isLeft: isLeft)
        let flags = [edit.isTyping, edit.marked != nil, isLeft, spelling.isPending, spelling.waits(in: 0..<10)].map { $0 ? "1" : "0" }.joined()
        let marks = spelling.marks.map { "\($0.lowerBound)-\($0.upperBound)" }.joined(separator: " ")
        print("\(edit.text)|\(edit.selection.lowerBound)-\(edit.selection.upperBound)|\(seen.lowerBound)-\(seen.upperBound)|\(checker.revision)|\(flags)|\(marks)")
    }
}
