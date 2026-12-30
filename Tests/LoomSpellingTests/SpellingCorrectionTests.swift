@testable import LoomSpelling
import XCTest

final class SpellingCorrectionTests: XCTestCase {
    func testTheCheckerAsksItsDictionariesAndItsService() throws {
        let english = try SpellingSamples.english(), service = Service()
        service.guesses = ["world"]
        let own = LoomSpellingChecker { _, done in done([english]) }, served = LoomSpellingChecker(service: service) { _, done in done([]) }
        let word = try XCTUnwrap(LoomSpellingWord.words(in: "wrold").first), name = try XCTUnwrap(LoomSpellingWord.words(in: "Wrold").first)
        for checker in [own, served] {
            var answers: [String?] = []
            _ = checker.misspellings(in: word.text)
            checker.correction(for: word, startsSentence: false) { answers.append($0) }
            checker.correction(for: name, startsSentence: true) { answers.append($0) }
            checker.correction(for: name, startsSentence: false) { answers.append($0) }
            XCTAssertEqual(answers, ["world", "World", nil])
        }
        XCTAssertEqual(service.searched, ["wrold", "Wrold"])
    }
}
