import CLoomBridge
import LoomBridge

public enum LoomSpellingScript: Hashable, Sendable, CaseIterable {
    case latin, greek, cyrillic, armenian, hebrew, arabic, devanagari, bengali, gurmukhi, gujarati, tamil, telugu, kannada, malayalam, sinhala, georgian, hangul

    var code: UInt8 { UInt8(Self.allCases.firstIndex(of: self) ?? 0) }

    init?(code: UInt8) {
        let all = Self.allCases
        guard Int(code) < all.count else { return nil }
        self = all[Int(code)]
    }

    public init?(_ letter: UInt16) {
        switch letter {
        case 0x41 ... 0x5A, 0x61 ... 0x7A, 0xAA, 0xBA, 0xC0 ... 0xD6, 0xD8 ... 0xF6, 0xF8 ... 0x2AF, 0x1E00 ... 0x1EFF, 0xFB00 ... 0xFB06: self = .latin
        case 0x370 ... 0x3FF, 0x1F00 ... 0x1FFF: self = .greek
        case 0x400 ... 0x52F, 0x1C80 ... 0x1C8F, 0x2DE0 ... 0x2DFF, 0xA640 ... 0xA69F: self = .cyrillic
        case 0x530 ... 0x58F: self = .armenian
        case 0x590 ... 0x5FF: self = .hebrew
        case 0x600 ... 0x6FF, 0x750 ... 0x77F, 0x8A0 ... 0x8FF, 0xFB50 ... 0xFDFF, 0xFE70 ... 0xFEFC: self = .arabic
        case 0x900 ... 0x97F: self = .devanagari
        case 0x980 ... 0x9FF: self = .bengali
        case 0xA00 ... 0xA7F: self = .gurmukhi
        case 0xA80 ... 0xAFF: self = .gujarati
        case 0xB80 ... 0xBFF: self = .tamil
        case 0xC00 ... 0xC7F: self = .telugu
        case 0xC80 ... 0xCFF: self = .kannada
        case 0xD00 ... 0xD7F: self = .malayalam
        case 0xD80 ... 0xDFF: self = .sinhala
        case 0x10A0 ... 0x10FF, 0x1C90 ... 0x1CBF: self = .georgian
        case 0x1100 ... 0x11FF, 0x3130 ... 0x318F, 0xAC00 ... 0xD7AF: self = .hangul
        default: return nil
        }
    }

    public init?(tag: String) {
        let parts = tag.lowercased().split { $0 == "-" || $0 == "_" }
        guard let language = parts.first else { return nil }
        if parts.contains("latn") || parts.contains("latin") {
            self = .latin
        } else if parts.contains("cyrl") {
            self = .cyrillic
        } else if parts.contains("arab") {
            self = .arabic
        } else if parts.contains("mong") {
            return nil
        } else {
            self.init(language: String(language))
        }
    }

    public init?(language: String) {
        switch language.lowercased() {
        case "el": self = .greek
        case "ru", "uk", "be", "bg", "mk", "sr", "kk", "ky", "tg", "tt", "mn", "ba", "cv", "os", "sah", "rue", "ce", "kv", "udm": self = .cyrillic
        case "hy": self = .armenian
        case "he", "iw", "yi": self = .hebrew
        case "ar", "fa", "ur", "ug", "ps", "ckb", "sd": self = .arabic
        case "hi", "mr", "ne", "sa", "bho", "mai": self = .devanagari
        case "bn", "as": self = .bengali
        case "pa": self = .gurmukhi
        case "gu": self = .gujarati
        case "ta": self = .tamil
        case "te": self = .telugu
        case "kn": self = .kannada
        case "ml": self = .malayalam
        case "si": self = .sinhala
        case "ka": self = .georgian
        case "ko": self = .hangul
        case "th", "lo", "km", "my", "bo", "ja", "zh": return nil
        default: self = .latin
        }
    }
}

public struct LoomSpellingWord: Equatable, Sendable {
    public let range: Range<Int>
    public let text: String
    public let script: LoomSpellingScript
    private let changes: UInt8

    public static func words(in text: String) -> [LoomSpellingWord] { SpellingReading(Array(text.utf16)).words }

    func mayChange(startsSentence: Bool) -> Bool { changes > (startsSentence ? 0 : 1) }

    fileprivate init?(_ answer: inout SpellingAnswer) {
        guard let start = answer.number(), let end = answer.number(), start <= end, let script = answer.byte().flatMap(LoomSpellingScript.init(code:)),
              let changes = answer.byte(), let text = answer.text() else { return nil }
        (range, self.text, self.script, self.changes) = (start ..< end, text, script, changes)
    }
}

struct SpellingLists {
    var ignored: [UInt16] = []
    var learned: [UInt16] = []
    var refused: [UInt16] = []
}

struct SpellingReading {
    var checked: Range<Int>
    var misspellings: [Range<Int>] = []
    var asked: [(word: String, script: LoomSpellingScript)] = []
    var finished: (word: LoomSpellingWord, startsSentence: Bool)?
    var typed: Range<Int>?
    var present = 0
    private var rest = SpellingAnswer(bytes: [])

    var words: [LoomSpellingWord] {
        var answer = rest, words: [LoomSpellingWord] = []
        for _ in 0 ..< (answer.number() ?? 0) {
            guard let word = LoomSpellingWord(&answer) else { break }
            words.append(word)
        }
        return words
    }

    init(_ letters: [UInt16], in range: Range<Int>? = nil, dictionaries: [LoomSpellingScript: [LoomSpellingDictionary]] = [:], served: Set<LoomSpellingScript> = [],
         lists: SpellingLists = SpellingLists(), mostLetters: Int = .max, caret: Int = .max, longestTurn: UInt64 = .max) {
        checked = (range ?? 0 ..< letters.count).clamped(to: letters.indices)
        guard !letters.isEmpty else { return }
        var ids: [UInt64] = [], scripts: [UInt8] = []
        for (script, list) in dictionaries {
            for dictionary in list {
                ids.append(dictionary.id)
                scripts.append(script.code)
            }
        }
        let system = served.reduce(UInt32(0)) { $0 | 1 << $1.code }
        guard let bytes = withExtendedLifetime(dictionaries, {
            LoomSpellingDictionary.read(loom_spelling_misspellings(ids, scripts, ids.count, system, letters, letters.count, checked.lowerBound, checked.upperBound, mostLetters,
                                                                   caret, longestTurn, lists.ignored, lists.ignored.count, lists.learned, lists.learned.count,
                                                                   lists.refused, lists.refused.count))
        }) else { return }
        var answer = SpellingAnswer(bytes: bytes)
        guard let start = answer.number(), let end = answer.number(), start <= end, let typedStart = answer.number(), let typedEnd = answer.number(), typedStart <= typedEnd,
              let mask = answer.number(), let found = answer.number() else { return }
        checked = start ..< end
        typed = typedStart < Int(UInt32.max) ? typedStart ..< typedEnd : nil
        present = mask
        for _ in 0 ..< found {
            guard let start = answer.number(), let end = answer.number(), start <= end else { return }
            misspellings.append(start ..< end)
        }
        guard let unknown = answer.number() else { return }
        for _ in 0 ..< unknown {
            guard let script = answer.byte().flatMap(LoomSpellingScript.init(code:)), let word = answer.text() else { return }
            asked.append((word, script))
        }
        guard let isFinished = answer.byte() else { return }
        if isFinished != 0 {
            guard let starts = answer.byte(), let word = LoomSpellingWord(&answer) else { return }
            finished = (word, starts != 0)
        }
        rest = answer
    }
}

private struct SpellingAnswer {
    let bytes: [UInt8]
    var at = 0

    mutating func byte() -> UInt8? {
        guard at < bytes.count else { return nil }
        defer { at += 1 }
        return bytes[at]
    }

    mutating func number() -> Int? {
        guard at + 4 <= bytes.count else { return nil }
        defer { at += 4 }
        return Int(LoomSpellingDictionary.u32(bytes, at))
    }

    mutating func text() -> String? {
        guard let count = number(), at + count <= bytes.count else { return nil }
        defer { at += count }
        return LoomSpellingDictionary.decodeUTF8(bytes, at, count)
    }
}
