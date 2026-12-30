import Foundation

typealias ValueBuffer = [Value]

public enum Value: Hashable {
    case null
    case bool(Bool)
    case int(Int)
    case double(Double)
    case string(String)
    case list([Value])
    case record(LoomRecord)
    case spans(LoomParsedSpans)

    @_disfavoredOverload
    @inline(__always)
    public static func record(_ fields: [String: Value]) -> Value { .record(LoomRecord(fields)) }

    @inlinable
    public var isNull: Bool {
        if case .null = self { return true }
        return false
    }

    public var isTruthy: Bool {
        switch self {
        case .null: return false
        case let .bool(b): return b
        case let .int(i): return i != 0
        case let .double(d): return d != 0
        case let .string(s): return !s.isEmpty
        case let .list(l): return !l.isEmpty
        case let .record(r): return !r.isEmpty
        case let .spans(s): return !s.isEmpty
        }
    }

    public var asDouble: Double? {
        switch self {
        case let .int(i): return Double(i)
        case let .double(d): return d
        case let .bool(b): return b ? 1 : 0
        case let .string(s): return Double(s)
        default: return nil
        }
    }

    @inlinable
    public var asFiniteDouble: Double? {
        guard let value = asDouble, value.isFinite else { return nil }
        return value
    }

    public var asCoordinate: CGFloat? {
        guard let value = asDouble, !value.isNaN else { return nil }
        return CGFloat(max(-LoomRuntimeLimits.coordinate, min(LoomRuntimeLimits.coordinate, value)))
    }

    @inlinable
    public var asFiniteFloat: Float? {
        guard let value = asFiniteDouble else { return nil }
        let narrowed = Float(value)
        return narrowed.isFinite ? narrowed : nil
    }

    @inlinable
    public func clampedFloat(in range: ClosedRange<Double>) -> Float? {
        asFiniteDouble.map { Float(min(max($0, range.lowerBound), range.upperBound)) }
    }

    @inlinable
    public func clampedFloat(limit: Double) -> Float? {
        clampedFloat(in: -limit...limit)
    }

    public var asInt: Int? {
        switch self {
        case let .int(i): return i
        case let .double(d): return d.isFinite && Swift.abs(d) < 9.2e18 ? Int(d) : nil
        case let .bool(b): return b ? 1 : 0
        case let .string(s): return Int(s)
        default: return nil
        }
    }

    public var asString: String? {
        if case let .string(s) = self { return s }
        return nil
    }

    public var asList: [Value]? {
        if case let .list(l) = self { return l }
        return nil
    }

    public var text: String {
        switch self {
        case .null: return ""
        case let .bool(b): return b ? "true" : "false"
        case let .int(i): return String(i)
        case let .double(d):
            if d.rounded() == d, abs(d) < 9.2e18 { return String(Int(d)) }
            return String(d)
        case let .string(s): return s
        case let .spans(s): return s.string
        case .list, .record:
            var out = ""
            var budget = LoomRuntimeLimits.stringBytes
            Value.append(self, to: &out, budget: &budget)
            return out
        }
    }

    private static func append(_ value: Value, to out: inout String, budget: inout Int) {
        func emit(_ s: String) {
            guard budget > 0 else { return }
            let n = s.utf8.count
            if n <= budget {
                out += s
                budget -= n
            } else {
                out += String(decoding: s.utf8.prefix(budget), as: UTF8.self)
                budget = 0
            }
        }
        switch value {
        case let .list(l):
            emit("[")
            for (i, item) in l.enumerated() {
                guard budget > 0 else { return }
                if i > 0 { emit(", ") }
                append(item, to: &out, budget: &budget)
            }
            emit("]")
        case let .record(r):
            emit("{")
            for (i, (key, item)) in r.enumerated() {
                guard budget > 0 else { return }
                if i > 0 { emit(", ") }
                emit(key + ": ")
                append(item, to: &out, budget: &budget)
            }
            emit("}")
        default:
            emit(value.text)
        }
    }
}

extension Value: ExpressibleByStringLiteral, ExpressibleByIntegerLiteral, ExpressibleByBooleanLiteral, ExpressibleByFloatLiteral, ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral {
    public init(stringLiteral value: String) { self = .string(value) }
    public init(integerLiteral value: Int) { self = .int(value) }
    public init(booleanLiteral value: Bool) { self = .bool(value) }
    public init(floatLiteral value: Double) { self = .double(value) }
    public init(arrayLiteral elements: Value...) { self = .list(elements) }
    public init(dictionaryLiteral elements: (String, Value)...) {
        self = .record(LoomRecord(pairs: elements))
    }
}

extension Array where Element == Value {
    @inlinable
    public func finiteDouble(at index: Int) -> Double? {
        indices.contains(index) ? self[index].asFiniteDouble : nil
    }

    @inlinable
    public func finiteFloat(at index: Int) -> Float? {
        indices.contains(index) ? self[index].asFiniteFloat : nil
    }

    @inlinable
    public func clampedFloat(at index: Int, in range: ClosedRange<Double>) -> Float? {
        indices.contains(index) ? self[index].clampedFloat(in: range) : nil
    }

    @inlinable
    public func clampedFloat(at index: Int, limit: Double) -> Float? {
        clampedFloat(at: index, in: -limit...limit)
    }
}
