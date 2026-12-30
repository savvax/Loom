import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class ShaderLanguageTests: XCTestCase {
    static let packageRoot = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

    static func builtInCorpus() throws -> [(name: String, source: String)] {
        builtInCorpus(try String(contentsOf: packageRoot.appendingPathComponent("Sources/LoomUI/Shaders/LoomShaders.metal"), encoding: .utf8))
    }

    static func builtInCorpus(_ text: String) -> [(name: String, source: String)] {
        var chunks: [String] = []
        var current = ""
        var depth = 0
        for line in text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n") {
            if depth == 0, current.isEmpty, line.hasPrefix("#") || line.trimmingCharacters(in: .whitespaces).isEmpty { continue }
            current += line + "\n"
            depth += line.filter { $0 == "{" }.count - line.filter { $0 == "}" }.count
            if depth == 0, line.contains("}") || line.hasSuffix(";") {
                chunks.append(current)
                current = ""
            }
        }
        let helpers = chunks.filter { $0.hasPrefix("static ") || $0.hasPrefix("constant ") }
        return chunks.compactMap { chunk -> (String, String)? in
            guard chunk.hasPrefix("LOOM_"), let open = chunk.firstIndex(of: "("), let close = chunk.firstIndex(of: ")") else { return nil }
            let name = String(chunk[chunk.index(after: open) ..< close])
            let used = helpers.filter { h in
                guard let paren = h.firstIndex(of: h.hasPrefix("constant ") ? "[" : "(") else { return false }
                if h.hasPrefix("constant ") { return chunk.contains(h[..<paren].split(separator: " ").last.map(String.init) ?? "_") }
                let helperName = h[..<paren].split(separator: " ").last.map(String.init) ?? ""
                return chunk.contains(helperName + "(") || helpers.contains { $0 != h && $0.contains(helperName + "(") && chunk.contains(($0[..<($0.firstIndex(of: "(") ?? $0.endIndex)].split(separator: " ").last.map(String.init) ?? "_") + "(") }
            }
            return (name, used.joined() + chunk)
        }
    }

    func testBuiltInShadersAreInsideTheSubset() throws {
        let corpus = try Self.builtInCorpus()
        XCTAssertGreaterThanOrEqual(corpus.count, 16)
        var failures: [String] = []
        let dump = ProcessInfo.processInfo.environment["LOOM_SHADER_DUMP"].map { URL(fileURLWithPath: $0) }
        for (name, source) in corpus {
            do {
                let program = try LoomShaderLanguage.compile(source, name: name)
                if let dump {
                    try (LoomShaderCode.header + "\n" + program.metalSource(name: name)).write(to: dump.appendingPathComponent("\(name).metal"), atomically: true, encoding: .utf8)
                }
            } catch {
                failures.append("\(name): \(error)")
            }
        }
        XCTAssertEqual(failures, [])
    }
}
