public struct LoomSpellingCheck: Equatable, Sendable {
    public let checked: Range<Int>
    public let misspellings: [Range<Int>]
    public let typed: Range<Int>?
}

public final class LoomSpellingChecker {
    public typealias Load = (LoomSpellingScript, @escaping ([LoomSpellingDictionary]) -> Void) -> Void
    public typealias Work = (_ find: @escaping @Sendable () -> [String], _ done: @escaping ([String]) -> Void) -> Void

    public var onChange: (() -> Void)?
    public private(set) var revision = 0

    private let load: Load
    private let work: Work
    private let keep: (String) -> Void
    private let service: LoomSpellingService?
    private var served: Set<LoomSpellingScript> = []
    private var answers = SpellingAnswers()
    private var dictionaries: [LoomSpellingScript: [LoomSpellingDictionary]] = [:]
    private var learned: Set<String>
    private var ignored: Set<String> = []
    private var packed: SpellingLists?

    public init(learned: some Sequence<String> = [], keep: @escaping (String) -> Void = { _ in }, work: @escaping Work = { find, done in done(find()) }, service: LoomSpellingService? = nil, load: @escaping Load) {
        self.learned = Set(learned)
        self.keep = keep
        self.work = work
        self.load = load
        self.service = service
        service?.onNews = { [weak self] news in
            guard let self else { return }
            self.packed = nil
            guard self.answers.take(news) else { return }
            self.announce()
        }
    }

    public func misspellings(in text: String) -> [Range<Int>] {
        let letters = Array(text.utf16)
        return check(letters, in: letters.indices).misspellings
    }

    public func check(_ letters: [UInt16], in range: Range<Int>, typingAt caret: Int? = nil, mostLetters: Int = .max, longestTurn: UInt64 = .max) -> LoomSpellingCheck {
        let reading = SpellingReading(letters, in: range, dictionaries: dictionaries, served: served, lists: lists(), mostLetters: mostLetters, caret: caret ?? .max, longestTurn: longestTurn)
        let before = revision
        for (code, script) in LoomSpellingScript.allCases.enumerated() where reading.present & 1 << code != 0 && dictionaries[script] == nil {
            startLoading(script)
        }
        if revision == before {
            let unknown = reading.asked.filter { answers.needs($0.word) }
            unknown.forEach { service?.check($0.word, $0.script) }
            if !unknown.contains(where: { answers.wrong.contains($0.word) }) {
                return LoomSpellingCheck(checked: reading.checked, misspellings: reading.misspellings, typed: reading.typed)
            }
        }
        return check(letters, in: range, typingAt: caret, mostLetters: mostLetters, longestTurn: longestTurn)
    }

    public func suggestions(for word: String, limit: Int = 8) -> [String] { finder(word, limit)() }

    public func suggestions(for word: String, limit: Int = 8, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping ([String]) -> Void) {
        guard limit > 0, let service, let found = LoomSpellingWord.words(in: word).first, served.contains(found.script) else { return work(finder(word, limit, isWanted), done) }
        service.suggestions(for: found.text, found.script, limit: limit, isWanted: isWanted, done: done)
    }

    public static func merged(_ lists: [[String]], limit: Int) -> [String] {
        var result: [String] = []
        for place in 0 ..< (lists.map(\.count).max() ?? 0) {
            for list in lists where place < list.count && !result.contains(list[place]) { result.append(list[place]) }
        }
        return Array(result.prefix(limit))
    }

    private func finder(_ word: String, _ limit: Int, _ isWanted: @escaping @Sendable () -> Bool = { true }) -> @Sendable () -> [String] {
        guard limit > 0, let word = LoomSpellingWord.words(in: word).first, let dictionaries = dictionaries[word.script] else { return { [] } }
        let text = word.text
        return {
            Self.merged(dictionaries.map { isWanted() ? $0.suggestions(for: text, limit: limit) : [] }, limit: limit)
        }
    }

    public func ignore(_ word: String) {
        guard ignored.insert(plain(word)).inserted else { return }
        changed()
    }

    public func learn(_ word: String) {
        let script = LoomSpellingWord.words(in: word).first?.script, word = plain(word)
        guard learned.insert(word).inserted else { return }
        if let service, let script, served.contains(script) {
            service.learn(word, script) { [keep] in if !$0 { keep(word) } }
        } else {
            keep(word)
        }
        changed()
    }

    private func plain(_ word: String) -> String { LoomSpellingWord.words(in: word).first?.text ?? word }

    private func lists() -> SpellingLists {
        if let packed { return packed }
        let made = SpellingLists(ignored: stamped(ignored), learned: stamped(learned), refused: stamped(answers.wrong))
        packed = made
        return made
    }

    private func stamped(_ words: Set<String>) -> [UInt16] {
        guard !words.isEmpty else { return [] }
        let stamp = UInt64.random(in: .min ... .max)
        return (0 ..< 4).map { UInt16(truncatingIfNeeded: stamp >> ($0 * 16)) } + LoomSpellingDictionary.pack(words)
    }

    private func changed() {
        packed = nil
        announce()
    }

    private func announce() {
        revision += 1
        onChange?()
    }

    private func startLoading(_ script: LoomSpellingScript) {
        dictionaries[script] = []
        load(script) { [weak self] found in
            guard let self, !found.isEmpty || self.service != nil else { return }
            self.dictionaries[script] = found
            if found.isEmpty { self.served.insert(script) }
            self.changed()
        }
    }
}
