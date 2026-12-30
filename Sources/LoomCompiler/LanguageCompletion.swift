import CLoomBridge
import LoomBridge
import Foundation
import LoomCore

struct CompletionTokenSnapshot {
    let document: LoomBridgeObject?

    static func scan(_ source: String, previousSource: String? = nil, previous: Self? = nil) -> Self {
        let id = previousSource == nil ? 0 : previous?.document?.id ?? 0
        return withExtendedLifetime(previous) {
            Self(document: try? LoomBridgeObject(loom_compiler_symbols(id, source, source.utf8.count)))
        }
    }

    var tokens: [CompilerReply.EditorToken]? {
        var reply = symbolQuery("tokens", [.int(0)], in: document)
        guard let text = reply.text() else { return nil }
        return try? JSONDecoder().decode([CompilerReply.EditorToken].self, from: Data(text.utf8))
    }
}

extension LoomRustReader {
    mutating func optionalText() -> String? { byte() == 1 ? text() : nil }

    mutating func symbolRange() -> NSRange? {
        guard let location = count(), let length = count() else { return nil }
        return NSRange(location: location, length: length)
    }

    mutating func parameterDocs() -> [LoomParameterDoc]? {
        items(minimum: 8) { input -> LoomParameterDoc? in
            guard let name = input.text() else { return nil }
            let type = input.optionalText(), fallback = input.optionalText()
            guard let optional = input.byte() else { return nil }
            return LoomParameterDoc(name: name, type: type, defaultValue: fallback, optional: optional != 0, summary: input.optionalText())
        }
    }

    mutating func pairs() -> [(String, String)]? {
        items(minimum: 8) { input -> (String, String)? in
            guard let name = input.text(), let value = input.text() else { return nil }
            return (name, value)
        }
    }
}

func symbolQuery(_ command: String, _ values: [Value], in document: LoomBridgeObject? = nil) -> LoomRustReader {
    let bytes = LoomRustPacket(.list([.string(command)] + values)).bytes
    let output = try? withExtendedLifetime(document) { try loom_symbol_query(document?.id ?? 0, bytes, bytes.count).bytes() }
    return LoomRustReader(output ?? [])
}

struct DocumentSymbols {
    let document: LoomBridgeObject?
    let source: String

    static func scan(_ source: String, snapshot: CompletionTokenSnapshot? = nil) -> DocumentSymbols {
        let tokens = snapshot ?? CompletionTokenSnapshot.scan(source)
        return DocumentSymbols(document: tokens.document, source: source)
    }

    var importedLibraries: Set<String> {
        var input = query("imports", 0)
        return Set(input.items { $0.text() } ?? [])
    }

    private func query(_ command: String, _ offset: Int, _ arguments: Value...) -> LoomRustReader {
        symbolQuery(command, [.int(offset)] + arguments, in: document)
    }

    func allDocEntries() -> [LoomDocEntry] {
        var input = query("entries", 0)
        return input.items(minimum: 32) { $0.completionEntry() } ?? []
    }
}

extension LoomCompletion {
    static func typedMembers(_ source: String, replacing range: NSRange, data: LoomCompletionData) -> [LoomCompletionItem]? {
        EditorRequest("members", source, NSMaxRange(range), data)?.completion()?.1
    }

    static func browserModuleEntries(_ source: String, data: LoomCompletionData) -> [LoomDocEntry] {
        guard let request = EditorRequest("modules", source, 0, data) else { return [] }
        var input = request.reader
        return input.items { request.entry(&$0) } ?? []
    }
}
