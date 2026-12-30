import CLoomBridge
import LoomBridge

public final class LoomSpellingDictionary: Sendable {
    private let object: LoomBridgeObject
    public let wordCount: Int

    var id: UInt64 { object.id }

    public init?(affixes: [UInt8], words source: [UInt8]) {
        let answer = loom_spelling_open(affixes, affixes.count, source, source.count)
        guard let object = try? LoomBridgeObject(answer) else { return nil }
        self.object = object
        wordCount = answer.length
    }

    public func suggestions(for word: String, limit: Int = 8) -> [String] {
        guard limit > 0 else { return [] }
        let units = Array(word.utf16)
        guard let bytes = withExtendedLifetime(object, { Self.read(loom_spelling_suggestions(id, units, units.count, limit)) }) else { return [] }
        var result: [String] = [], at = 0
        while at + 3 < bytes.count {
            let count = Int(Self.u32(bytes, at))
            at += 4
            guard at + count <= bytes.count else { break }
            result.append(Self.decodeUTF8(bytes, at, count))
            at += count
        }
        return result
    }

    static func read(_ answer: LoomBridgeAnswer) -> [UInt8]? {
        guard answer.state == LOOM_BRIDGE_DONE else { return nil }
        guard answer.id != 0 else { return [] }
        return try? answer.bytes()
    }

    static func pack(_ words: some Collection<String>) -> [UInt16] {
        var out: [UInt16] = []
        out.reserveCapacity(words.count * 10)
        for word in words {
            let units = word.utf16, count = UInt32(units.count)
            out.append(UInt16(truncatingIfNeeded: count))
            out.append(UInt16(truncatingIfNeeded: count >> 16))
            out.append(contentsOf: units)
        }
        return out
    }

    static func u32(_ bytes: [UInt8], _ at: Int) -> UInt32 {
        UInt32(bytes[at]) | UInt32(bytes[at + 1]) << 8 | UInt32(bytes[at + 2]) << 16 | UInt32(bytes[at + 3]) << 24
    }

    static func decodeUTF8(_ bytes: [UInt8], _ at: Int, _ count: Int) -> String {
        String(decoding: bytes[at ..< at + count], as: UTF8.self)
    }
}
