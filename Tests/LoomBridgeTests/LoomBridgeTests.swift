import CLoomBridge
import LoomBridge
import LoomSpelling
import XCTest

final class LoomBridgeTests: XCTestCase {
    private func places(_ text: String) -> [UInt32] {
        LoomSpellingWord.words(in: text).flatMap { [UInt32($0.range.lowerBound), UInt32($0.range.upperBound)] }
    }

    private func isSpace(_ u: UInt16) -> Bool {
        if u < 0x80 { return u == 0x20 || u >= 0x09 && u <= 0x0D }
        return u == 0x85 || u == 0xA0 || u >= 0x1680 && (u == 0x1680 || u == 0x3000 || u >= 0x2000 && (u <= 0x200A || u == 0x2028 || u == 0x2029 || u == 0x202F || u == 0x205F))
    }

    private func isLetter(_ u: UInt16, _ scalar: Unicode.Scalar) -> Bool {
        if u < 0x80 { return u | 0x20 >= 0x61 && u | 0x20 <= 0x7A }
        switch scalar.properties.generalCategory {
        case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter, .nonspacingMark, .spacingMark: return true
        default: return false
        }
    }

    private func isUpper(_ u: UInt16, _ scalar: Unicode.Scalar) -> Bool {
        if u == 0x130 { return true }
        let mapped = scalar.properties.lowercaseMapping.utf16
        return mapped.count == 1 && mapped.first != u
    }

    private func expectedUnicode16Places(_ known: [Unicode.Scalar]) -> [UInt32] {
        var out: [UInt32] = []
        out.reserveCapacity(known.count * 6)
        var offset: UInt32 = 0
        for scalar in known {
            let u = UInt16(scalar.value)
            let letter = isLetter(u, scalar)
            let latin = LoomSpellingScript(u) == .latin || u >= 0x300 && u <= 0x36F
            let joiner = u == 0x27 || u == 0x2019 || u == 0x2D || u == 0x2011 || u == 0xAD || u == 0x200C || u == 0x200D
            let code = u >= 0x30 && u <= 0x39 || u == 0x5F
            if isSpace(u) {
                out += [offset, offset + 2, offset + 3, offset + 5, offset + 6, offset + 8, offset + 10, offset + 12]
            } else if u != 0x40, u != 0x23, u != 0x5C {
                if u != 0x2E {
                    if letter {
                        if latin { out += [offset, offset + 5] }
                    } else if joiner {
                        out += [offset, offset + 5]
                    } else if !code {
                        out += [offset, offset + 2, offset + 3, offset + 5]
                    }
                }
                if letter {
                    if isUpper(u, scalar) {
                        out += [offset + 6, offset + 8]
                        if latin { out += [offset + 9, offset + 12] }
                    }
                } else if code {
                    out += [offset + 6, offset + 8]
                } else {
                    out += [offset + 6, offset + 8, offset + 10, offset + 12]
                }
            }
            offset += 13
        }
        return out
    }

    func testWordsKeepTheirPlacesInTheText() {
        let cases: [(String, [UInt32])] = [
            ("", []),
            (" ", []),
            ("a", []),
            ("hello, wrold", [0, 5, 7, 12]),
            ("👍🏽 привет", [5, 11]),
            ("машина-лапма и т.д. «кавычки»", [0, 12, 21, 28]),
            ("me@example.com ~/one and/or", [21, 24, 25, 27]),
            ("caf\u{65}\u{301} мо\u{438}\u{306} שלום", [0, 5, 6, 10, 11, 15]),
        ]
        for (text, expected) in cases {
            XCTAssertEqual(places(text), expected, text)
        }
        let long = String(repeating: "one два ", count: 20_000)
        let expected = (0 ..< 20_000).flatMap { index -> [UInt32] in
            let at = UInt32(index * 8)
            return [at, at + 3, at + 4, at + 7]
        }
        XCTAssertEqual(places(long), expected)
    }

    func testEveryLetterOfUnicode16IsReadAsInSwift() throws {
        let known = (0 ... UInt16.max).compactMap(Unicode.Scalar.init).filter { ($0.properties.age?.major ?? .max) <= 16 }
        let text = known.map { "ab\($0)ab ab.\($0)ab" }.joined(separator: " ")
        XCTAssertGreaterThan(known.count, 50_000)
        XCTAssertEqual(places(text), expectedUnicode16Places(known))
    }

    func testAnAnswerIsReadWholeAndFreedOnce() throws {
        let input: [UInt8] = [0, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 7, 0, 0, 0]
        let stored: [UInt8] = [1, 16, 0, ~16, 0xFF] + input
        let answer = loom_wire_bytes_unpack(LOOM_WIRE_BYTES_DEFLATE, stored, stored.count, input.count)
        XCTAssertEqual([UInt64(answer.length), UInt64(answer.state)], [16, UInt64(LOOM_BRIDGE_DONE)])
        for length in [0, 15, 17] {
            var buffer = [UInt8](repeating: 7, count: length)
            XCTAssertFalse(loom_bridge_read(answer.id, &buffer, length))
            XCTAssertEqual(buffer, Array(repeating: 7, count: length))
        }
        XCTAssertEqual(try answer.numbers(), [0, 3, 4, 7])
        XCTAssertFalse(loom_bridge_free(answer.id))
        XCTAssertThrowsError(try answer.bytes()) { XCTAssertEqual($0 as? LoomBridgeError, .failed) }
    }

    private func numbers(in bytes: [UInt8]) -> [UInt32] {
        stride(from: 0, to: bytes.count - 3, by: 4).map { at in (0 ..< 4).reduce(0) { $0 | UInt32(bytes[at + $1]) << (8 * $1) } }
    }

    func testNumbersAreTheWholeWordsOfTheBytes() throws {
        for length in Array(0 ... 9) + [254, 255] {
            let input = (0 ..< length).map { UInt8(truncatingIfNeeded: ($0 + length) &* 0x9E37_79B9 >> 13) }
            let stored = [1, UInt8(length), 0, ~UInt8(length), 0xFF] + input
            XCTAssertEqual(try loom_wire_bytes_unpack(LOOM_WIRE_BYTES_DEFLATE, stored, stored.count, length).numbers(), numbers(in: input))
        }
        XCTAssertEqual(try loom_3d_card_grid(3).numbers(), numbers(in: try loom_3d_card_grid(3).bytes()))
    }

    func testARefusalAndAPanicAreErrors() {
        for (state, error) in [(LOOM_BRIDGE_REFUSED, LoomBridgeError.refused), (LOOM_BRIDGE_FAILED, .failed)] {
            XCTAssertThrowsError(try LoomBridgeObject(LoomBridgeAnswer(id: 0, length: 0, state: state))) { XCTAssertEqual($0 as? LoomBridgeError, error) }
        }
    }
}
