@testable import LoomSpelling
import XCTest

final class SpellingCheckerTests: XCTestCase {
    private func texts(_ text: String) -> [String] { LoomSpellingWord.words(in: text).map(\.text) }

    private func checker(learned: [String] = [], keep: @escaping (String) -> Void = { _ in }) throws -> LoomSpellingChecker {
        let english = try SpellingSamples.english(), russian = try SpellingSamples.russian()
        return LoomSpellingChecker(learned: learned, keep: keep) { script, done in
            switch script {
            case .latin: done([english])
            case .cyrillic: done([russian])
            default: break
            }
        }
    }

    private func marked(_ checker: LoomSpellingChecker, _ text: String) -> [String] {
        let units = Array(text.utf16)
        return checker.misspellings(in: text).map { String(decoding: units[$0], as: UTF16.self) }
    }

    func testWordsOfAText() {
        XCTAssertEqual(texts("Hello, world! It's 5pm (well-known) x"), ["Hello", "world", "It's", "well-known"])
        XCTAssertEqual(texts("слово.Другое и т.д. «кавычки»"), ["слово", "Другое", "кавычки"])
        XCTAssertEqual(LoomSpellingWord.words(in: "👍🏽 привет").map(\.range), [5..<11])
    }

    func testAddressesNamesAndCodeAreNoWords() {
        XCTAssertEqual(texts("see https://telegrm.org/blgo www.exmaple.com me@exmaple.com @durvo #hashtga /strat a\\b file_nmae sha256 v2ray USB"), ["see"])
        XCTAssertEqual(texts("and/or iPhoneом"), ["and", "or"])
    }

    func testMarksCoverOnlyTheWrongPart() throws {
        let checker = try checker()
        XCTAssertEqual(marked(checker, "hello wrold, привет мошина"), ["wrold", "мошина"])
        XCTAssertEqual(marked(checker, "машина-лапма"), ["лапма"])
        XCTAssertEqual(["\u{85}", "\u{1680}", "\u{202F}", "\u{205F}"].map { checker.misspellings(in: "@durvo\($0)wrold машина-лапма") }, Array(repeating: [7..<12, 20..<25], count: 4))
        XCTAssertEqual(marked(checker, "hello world"), [])
    }

    func testSignsInsideCatalanAndHebrewWordsAreNoMistakes() throws {
        let catalan = try SpellingSamples.dictionary("SET UTF-8\nTRY ií·\n", "5\npel·lícula\npel\nlel·la\ncol·locar-los\nlos\n")
        let french = try SpellingSamples.dictionary("SET UTF-8\nTRY esn\nBREAK 2\nBREAK -\nBREAK ·\n", "3\nactuel\nle\nprofessionnel\n")
        let hebrew = try SpellingSamples.dictionary("SET UTF-8\n", "4\nמנכ\"ל\nג'ירפה\nהגדרות\nשלום\n")
        let table: [(LoomSpellingDictionary, String, wrong: [String], first: String?)] = [
            (catalan, "pel·lícula PEL·LÍCULA pel·lícula-pel col·locar-los SQL·LLM", [], nil),
            (catalan, "pel·licula", ["pel·licula"], "pel·lícula"),
            (catalan, "pel·lícula-pelk", ["pelk"], "pel"),
            (catalan, "pelkl·lel·la", ["pelkl·lel·la"], nil),
            (catalan, "pel·licula-pelk", ["pel·licula", "pelk"], "pel·lícula"),
            (french, "actuel·le·s professionnel·le actuel·le-actuel", [], nil),
            (french, "professionel·le·s", ["professionel"], "professionnel"),
            (french, "acteul·le·s", ["acteul"], "actuel"),
            (french, "x-actuel·le·s", ["x-actuel"], "actuel"),
            (french, "actuel·lookng CANCEL·LAT", ["lookng", "CANCEL"], nil),
            (hebrew, "מנכ\"ל מנכ״ל ג׳ירפה ב\"הגדרות\" ב\"מנכ״ל\" ב׳שלום-הגדרות מנכ\"ל-שלום מנכ\"ל2 א\"ב", [], nil),
            (hebrew, "מנכ״ל-הגדררות", ["הגדררות"], "הגדרות"),
            (hebrew, "WhatsAppב\"הגדרות\" abcב\"הגדרות\"", [], nil),
            (hebrew, Array(repeating: "מנכ\"ל", count: 30).joined(separator: "\""), Array(repeating: "מנכ", count: 30), nil),
            (hebrew, "הגדררות\"שלום2\" abcב\"הגדררות\"", ["הגדררות", "הגדררות"], "הגדרות"),
            (hebrew, "מנכ\"ק", ["מנכ"], nil),
        ]
        XCTAssertEqual(texts("pel\"lícula pel·pel"), ["pel", "lícula", "pel", "pel"])
        for (dictionary, text, wrong, first) in table {
            let checker = LoomSpellingChecker { _, done in done([dictionary]) }
            XCTAssertEqual(marked(checker, text), wrong, text)
            XCTAssertEqual(wrong.first.flatMap { checker.suggestions(for: $0).first }, first, text)
        }
    }

    func testJoinedRangesSurviveLearningAndIgnoring() throws {
        let dictionary = try SpellingSamples.dictionary("SET UTF-8\nTRY ·\n", "1\npel\n")
        let checker = LoomSpellingChecker { _, done in done([dictionary]) }
        let text = "👍🏽 pel·licula-pelk"
        XCTAssertEqual(checker.misspellings(in: text), [5..<15, 16..<20])
        checker.learn("pel·licula")
        XCTAssertEqual(marked(checker, text), ["pelk"])
        checker.ignore("pelk")
        XCTAssertEqual(marked(checker, text), [])
    }

    func testInvisibleAndUnbreakableHyphensAndLooseMarksAreNoMistakes() throws {
        let checker = try checker()
        XCTAssertEqual(marked(checker, "hel\u{AD}lo кто\u{2011}то по\u{2011}русски"), [])
        XCTAssertEqual(marked(checker, "hello caf\u{65}\u{301}"), [])
        XCTAssertEqual(LoomSpellingWord.words(in: "мо\u{438}\u{306} дом").map(\.text), ["мой", "дом"])
        XCTAssertEqual(LoomSpellingWord.words(in: "мо\u{438}\u{306} дом").map(\.range), [0..<4, 5..<8])
        XCTAssertEqual(marked(checker, "машина\u{2011}лап\u{AD}ма"), ["лап\u{AD}ма"])
        XCTAssertEqual(checker.suggestions(for: "лап\u{AD}ма").first, "лампа")
    }

    func testScriptsWithoutSpacesAreLeftOut() {
        XCTAssertEqual(LoomSpellingWord.words(in: "สวัสดีครับ 你好 こんにちは"), [])
        XCTAssertNil(LoomSpellingScript(language: "th"))
    }

    func testAScriptWithoutADictionaryIsNotChecked() throws {
        XCTAssertEqual(marked(try checker(), "γεια σου hello"), [])
    }

    func testNothingIsMarkedUntilTheDictionaryIsThere() throws {
        var finish: (([LoomSpellingDictionary]) -> Void)?, asked = 0
        let checker = LoomSpellingChecker { _, done in (finish, asked) = (done, asked + 1) }
        var changes = 0
        checker.onChange = { changes += 1 }
        XCTAssertEqual(checker.misspellings(in: "wrold and wrold"), [])
        XCTAssertEqual(checker.misspellings(in: "wrold"), [])
        XCTAssertEqual(asked, 1)
        finish?([try SpellingSamples.english()])
        XCTAssertEqual(changes, 1)
        XCTAssertEqual(checker.misspellings(in: "wrold"), [0..<5])
        XCTAssertEqual(checker.suggestions(for: "wrold").first, "world")
    }

    func testSuggestionsOfSeveralDictionariesTakeTurns() throws {
        let first = try SpellingSamples.dictionary("SET UTF-8\nTRY abcdt\n", "2\ncat\nbat\n"), second = try SpellingSamples.dictionary("SET UTF-8\nTRY rh\n", "2\nrat\nhat\n")
        let checker = LoomSpellingChecker { _, done in done([first, second]) }
        XCTAssertEqual(checker.misspellings(in: "cat rat zat"), [8..<11])
        XCTAssertEqual(checker.suggestions(for: "zat"), ["bat", "rat", "cat", "hat"])
        XCTAssertEqual(checker.suggestions(for: "zat", limit: 1), ["bat"])
    }

    func testIgnoredAndLearnedWords() throws {
        var kept: [String] = [], changes = 0
        let checker = try checker(learned: ["телега"]) { kept.append($0) }
        XCTAssertEqual(marked(checker, "loomy мошина Телега"), ["loomy", "мошина"])
        checker.onChange = { changes += 1 }
        let revision = checker.revision
        checker.ignore("loomy")
        XCTAssertEqual(marked(checker, "loomy мошина"), ["мошина"])
        checker.learn("мо\u{AD}шина")
        checker.learn("мошина")
        XCTAssertEqual(marked(checker, "loomy мошина Мошина"), [])
        XCTAssertEqual(kept, ["мошина"])
        XCTAssertEqual(changes, 2)
        XCTAssertEqual(checker.revision, revision + 2)
    }

    func testPathsAndLongTextWithoutSpacesAreNoWords() {
        XCTAssertEqual(texts("~/wrold ./wrold ../wrold /wrold this/that"), ["this", "that"])
        let short = String(repeating: "wrold,", count: 42), long = String(repeating: "wrold,", count: 43)
        XCTAssertEqual(texts(short + " hello " + long).count, 43)
    }

    func testAPartOfATextIsReadAsInTheWhole() throws {
        let checker = try checker(), letters = Array("one two-three, @four five".utf16)
        XCTAssertEqual(checker.check(letters, in: 6..<6).checked, 4..<14)
        XCTAssertEqual(checker.check(letters, in: 3..<4).checked, 0..<14)
        XCTAssertEqual(checker.check(letters, in: 90..<99).checked, 21..<25)
        XCTAssertEqual(checker.check(Array(repeating: 0x61, count: 10_000), in: 5_000..<5_000).checked, 4_743..<5_257)
        XCTAssertEqual(checker.check(letters, in: 0..<letters.count, typingAt: 5).typed, 4..<13)
    }

    func testLongTextChecksWholeTextAndMatchesWordByWord() throws {
        let checker = try checker()
        let chunk = "hello wrold машина-лапма привет мошина "
        let long = String(repeating: chunk, count: 400)
        let whole = checker.misspellings(in: long)
        let letters = Array(long.utf16)
        var turns: [Range<Int>] = [], at = 0
        while at < letters.count {
            let turn = checker.check(letters, in: at..<letters.count, longestTurn: 0)
            turns = turns.filter { !$0.overlaps(turn.checked) } + turn.misspellings
            at = turn.checked.upperBound
        }
        XCTAssertEqual(whole.count, 1_200)
        XCTAssertEqual(whole, turns)
        checker.learn("wrold")
        XCTAssertEqual(checker.misspellings(in: long).count, 800)
    }
}
