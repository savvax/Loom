import Foundation
import LoomCore

public struct LoomPreviewStateSlot: Equatable {
    public let name: String
    public let value: String
}

public struct LoomPreviewEvent: Equatable {
    public let time: Date
    public let name: String
    public let arguments: String
}

public struct LoomPreviewTreeRow: Equatable {
    public let index: Int
    public let depth: Int
    public let kind: String
    public let identifier: String
    public let frame: CGRect
    public let layers: Int
    public let flags: String
}

final class LoomPreviewEventLog {
    private(set) var events: [LoomPreviewEvent] = []
    var maxEvents: Int {
        didSet { trim() }
    }

    init(maxEvents: Int = 200) {
        self.maxEvents = maxEvents
    }

    func append(name: String, arguments: [Value], redact: ((Value) -> Value?)? = nil, time: Date = Date()) {
        let formatted = arguments.map { (redact?($0) ?? $0).literal }.joined(separator: ", ")
        events.append(LoomPreviewEvent(time: time, name: name, arguments: formatted))
        trim()
    }

    func clear() {
        events.removeAll()
    }

    private func trim() {
        let limit = max(0, maxEvents)
        if events.count > limit { events.removeFirst(events.count - limit) }
    }
}

public enum LoomEditorConsentState: Equatable {
    case allowed
    case blocked(title: String, detail: String)
}

protocol LoomPreviewCompilationFailure {
    var message: String { get }
    var line: Int { get }
    var column: Int { get }
}

enum LoomPreviewSessionTransition {
    case show
    case blocked(title: String, detail: String)
    case error(String)
    case recompile
}

struct LoomPreviewSessionState<Compilation> {
    private let sourceOf: (Compilation) -> String
    private(set) var compilation: Compilation?
    private(set) var blockedCompilation: Compilation?
    private(set) var blocked: (title: String, detail: String)?
    private(set) var error: String?

    init(source: @escaping (Compilation) -> String) {
        sourceOf = source
    }

    func source(fallback: String) -> String {
        if let compilation { return sourceOf(compilation) }
        if let blockedCompilation { return sourceOf(blockedCompilation) }
        return fallback
    }

    mutating func fail(_ error: Error) {
        if let failure = error as? LoomPreviewCompilationFailure {
            self.error = failure.line > 0 ? "\(failure.line):\(failure.column): \(failure.message)" : failure.message
        } else {
            self.error = "\(error)"
        }
    }

    mutating func evaluate(_ pending: Compilation, validatesBeforePreview: Bool, preValidationError: String?, consent: LoomEditorConsentState) -> LoomPreviewSessionTransition {
        if validatesBeforePreview, let problem = preValidationError {
            error = problem
            return .error(problem)
        }
        switch consent {
        case let .blocked(title, detail):
            blockedCompilation = pending
            blocked = (title, detail)
            compilation = nil
            error = nil
            return .blocked(title: title, detail: detail)
        case .allowed:
            return .show
        }
    }

    mutating func activate(_ pending: Compilation) {
        blockedCompilation = nil
        blocked = nil
        compilation = pending
        error = nil
    }

    mutating func reviewConsent(_ pending: Compilation) -> LoomPreviewSessionTransition {
        guard let blockedCompilation, sourceOf(blockedCompilation) == sourceOf(pending) else { return .recompile }
        self.blockedCompilation = nil
        blocked = nil
        compilation = pending
        return .show
    }

    mutating func stopPreview() {
        compilation = nil
    }

    mutating func release() {
        blockedCompilation = nil
        blocked = nil
        compilation = nil
        error = nil
    }
}

struct LoomPreviewSymbol {
    let name: String
    let size: Double
    let color: String

    static func parse(_ key: String) -> LoomPreviewSymbol? {
        guard key.hasPrefix("symbol:") else { return nil }
        guard key.utf8.count <= 128 else { return nil }
        let parts = key.split(separator: ":")
        guard parts.count == 4 else { return nil }
        guard let size = Double(parts[2]), (1...128).contains(size) else { return nil }
        let color = parts[3] == "gray" ? "secondary" : String(parts[3])
        return LoomPreviewSymbol(name: String(parts[1]), size: size, color: color)
    }
}
