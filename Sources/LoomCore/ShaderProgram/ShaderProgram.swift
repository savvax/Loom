import Foundation
import CLoomBridge
import LoomBridge

public struct LoomShaderProgramError: Error, Equatable, CustomStringConvertible {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var description: String { message }
}

public enum LoomShaderKind: String, CaseIterable, Sendable {
    case color, distortion, layer, fill, instance, material, place
}

public enum LoomShaderInput: Int, CaseIterable, Sendable {
    case position, color, size, time, scale, targetSize
    case instanceUV, instanceCellUV, instanceOpacity, instanceCell, instanceIndex, instanceArgs, instanceCellRect, instanceCellBox
    case surfaceWorld, surfaceNormal, surfaceColor, surfaceView, surfaceScreen
    case camera, light, viewport
    case surfaceLocal, surfaceLocalNormal, surfaceLocalView, surfaceModel

    var components: Int {
        switch self {
        case .position, .size, .targetSize, .instanceUV, .instanceCellUV, .surfaceScreen, .viewport: 2
        case .time, .scale, .instanceOpacity, .instanceCell, .instanceIndex: 1
        case .surfaceModel: 9
        case .color, .instanceArgs, .instanceCellRect, .instanceCellBox, .surfaceColor, .camera, .light: 4
        case .surfaceWorld, .surfaceNormal, .surfaceView, .surfaceLocal, .surfaceLocalNormal, .surfaceLocalView: 3
        }
    }
}

public enum LoomShaderImage: Int, CaseIterable, Sendable {
    case input0, input1, layer, source
}

public struct LoomShaderProgram: Sendable {
    public static let version = 1
    public let kind: LoomShaderKind
    let object: LoomBridgeObject

    public init(value: Value) throws { try self.init(value: value, name: nil) }

    init(value: Value, name: String?) throws {
        guard case let .record(r) = value, r["v"]?.asInt == Self.version, case let .string(label)? = r["kind"],
              let kind = LoomShaderKind(rawValue: label), let code = LoomShaderKind.allCases.firstIndex(of: kind),
              let g = r["g"], let gv = r["gv"], let f = r["f"] else { throw LoomShaderProgramError("not a Loom shader program") }
        var words = [UInt64(code)]
        func put(_ v: Value, _ depth: Int) throws {
            guard words.count < 2 << 20, depth <= 264 else { throw LoomShaderProgramError("shader program is too large") }
            switch v {
            case let .int(i):
                if let small = UInt32(exactly: i) { words.append(UInt64(small)) }
                else { words.append(0x2_0000_0000); words.append(UInt64(bitPattern: Int64(i))) }
            case let .list(items):
                guard items.count <= 1 << 20 else { throw LoomShaderProgramError("shader program is too large") }
                words.append(0x1_0000_0000 + UInt64(items.count))
                for item in items { try put(item, depth + 1) }
            case let .bool(b): words.append(b ? 0x2_0000_0003 : 0x2_0000_0002)
            case let .double(n): words.append(0x2_0000_0001); words.append(n.bitPattern)
            case let .string(s):
                if s.utf8.count <= 16_384, let n = Double(s) { words.append(0x2_0000_0001); words.append(n.bitPattern) }
                else { words.append(0x2_0000_0004) }
            case let .record(function) where depth == 1:
                words.append(0x2_0000_0005)
                try put(function["p"]?.asInt.map(Value.int) ?? .null, 2)
                try put(function["l"] ?? .null, 2)
                try put(function["r"]?.asInt.map(Value.int) ?? .null, 2)
                try put(function["b"] ?? .null, 2)
            default: words.append(0x2_0000_0004)
            }
        }
        try put(g, 0)
        try put(gv, 0)
        try put(f, 0)
        let answer = name.map { loom_shader_program(words, words.count, $0, $0.utf8.count) }
            ?? loom_shader_program(words, words.count, nil, 0)
        if answer.length > 0, let reason = try? answer.bytes() {
            throw LoomShaderProgramError(String(decoding: reason, as: UTF8.self))
        }
        do { object = try LoomBridgeObject(answer) }
        catch { throw LoomShaderProgramError("bad shader program") }
        self.kind = kind
    }

    public func metalSource(name: String) -> String {
        let name = Array(name.utf8)
        return withExtendedLifetime(object) {
            let result = loom_shader_metal(object.id, name, name.count)
            return (try? String(decoding: result.bytes(), as: UTF8.self)) ?? ""
        }
    }

    public func hostWords() throws -> [UInt32] {
        let words = try withExtendedLifetime(object) { try loom_shader_words(object.id).numbers() }
        guard words.first != 0 else {
            throw LoomShaderProgramError(String(decoding: words.dropFirst().map { UInt8(truncatingIfNeeded: $0) }, as: UTF8.self))
        }
        return words
    }
}
