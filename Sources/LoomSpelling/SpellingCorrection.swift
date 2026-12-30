import CLoomBridge
import LoomBridge

extension LoomSpellingWord {
    public static func finished(in letters: [UInt16]) -> (word: LoomSpellingWord, startsSentence: Bool)? { SpellingReading(letters, in: letters.count ..< letters.count).finished }
}

extension LoomSpellingChecker {
    public func correction(for word: LoomSpellingWord, startsSentence: Bool, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping (String?) -> Void) {
        guard word.mayChange(startsSentence: startsSentence) else { return done(nil) }
        suggestions(for: word.text, isWanted: isWanted) { done(SpellingCorrection.choice(for: word.text, among: $0)) }
    }
}

enum SpellingCorrection {
    static func choice(for word: String, among found: [String]) -> String? {
        let units = Array(word.utf16), candidates = LoomSpellingDictionary.pack(found)
        guard let bytes = LoomSpellingDictionary.read(loom_spelling_choice(units, units.count, candidates, candidates.count)), !bytes.isEmpty else { return nil }
        return LoomSpellingDictionary.decodeUTF8(bytes, 0, bytes.count)
    }
}
