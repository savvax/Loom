import CLoomBridge
import Foundation
import LoomBridge

public final class LoomShaderMachine {
    public typealias Sampler = (LoomShaderImage, SIMD2<Float>, Float?) -> SIMD4<Float>
    public static let maxRegisters = 262_144
    public let kind: LoomShaderKind
    public let cost: Double
    public let work: Double
    public let bytes: Int
    let worker: LoomBridgeObject
    private let used: UInt64
    private var changes: UInt64 = 0
    private(set) var registers = [SIMD4<Float>](repeating: .zero, count: 8 + LoomShaderInput.allCases.count * 4 + 5)
    private final class SampleSlot {
        private static let lock = NSLock()
        private static let slots = (0..<64).map { SampleSlot(UInt64($0)) }
        private static var free = slots
        private static var extra: [UInt64: SampleSlot] = [:]
        private static var next = UInt64(slots.count)
        let id: UInt64
        var body: Sampler?

        private init(_ id: UInt64) { self.id = id }

        static func take() -> SampleSlot {
            lock.withLock {
                if let slot = free.popLast() { return slot }
                let slot = SampleSlot(next)
                extra[next] = slot
                next += 1
                return slot
            }
        }

        static func lookup(_ id: UInt64) -> Sampler? {
            if id < slots.count { return slots[Int(id)].body }
            return lock.withLock { extra[id]?.body }
        }

        func release() {
            body = nil
            Self.lock.withLock {
                if id < Self.slots.count { Self.free.append(self) }
                else { Self.extra[id] = nil }
            }
        }
    }

    private var slot: SampleSlot?
    public var sampler: Sampler {
        get { slot?.body ?? { _, _, _ in .zero } }
        set {
            if slot == nil { slot = SampleSlot.take() }
            slot?.body = newValue
        }
    }

    deinit { slot?.release() }

    public init(_ program: LoomShaderProgram) throws {
        let info = program.object
        var words = [UInt64](repeating: 0, count: 4)
        do {
            worker = try withExtendedLifetime(info) { try LoomBridgeObject(loom_shader_machine(info.id)) }
            guard loom_shader_info(worker.id, &words, 4) == LOOM_BRIDGE_DONE else { throw LoomBridgeError.failed }
        } catch {
            throw LoomShaderProgramError("shader program does not fit the CPU evaluator")
        }
        kind = program.kind
        cost = Double(bitPattern: words[0])
        used = words[1]
        bytes = Int(words[2])
        work = Double(bitPattern: words[3])
    }

    public func uses(_ input: LoomShaderInput) -> Bool { used & (1 << input.rawValue) != 0 }

    @inline(__always)
    private func update(_ input: LoomShaderInput) -> Int {
        changes |= 1 << (8 + input.rawValue)
        return 8 + 4 * input.rawValue
    }

    public func set(_ input: LoomShaderInput, _ v: SIMD4<Float>) {
        guard uses(input) else { return }
        let at = update(input)
        for k in 0..<min(4, input.components) { registers[at + k] = SIMD4(repeating: v[k]) }
    }

    public func set(_ input: LoomShaderInput, _ values: [Float]) {
        guard uses(input) else { return }
        let at = update(input)
        for k in 0..<min(values.count, input.components) { registers[at + k] = SIMD4(repeating: values[k]) }
    }

    public func set(_ input: LoomShaderInput, lanes x: SIMD4<Float>, _ y: SIMD4<Float> = .zero, _ z: SIMD4<Float> = .zero, _ w: SIMD4<Float> = .zero) {
        guard uses(input) else { return }
        let at = update(input)
        registers[at] = x
        registers[at + 1] = y
        registers[at + 2] = z
        registers[at + 3] = w
    }

    public func setArgument(_ index: Int, _ v: SIMD4<Float>) {
        guard (0..<8).contains(index) else { return }
        changes |= 1 << index
        registers[index] = v
    }

    private static let samplePixel: LoomShaderSample = { context, image, x, y, hasLevel, level in
        guard let texture = LoomShaderImage(rawValue: Int(image)), let sample = SampleSlot.lookup(context) else { return LoomShaderColor() }
        let pixel = sample(texture, SIMD2(x, y), hasLevel ? level : nil)
        return LoomShaderColor(r: pixel.x, g: pixel.y, b: pixel.z, a: pixel.w)
    }

    func withSampler<Result>(_ body: (LoomShaderSample?, UInt64) -> Result) -> Result {
        guard let slot else { return body(nil, 0) }
        return withExtendedLifetime(self) { body(Self.samplePixel, slot.id) }
    }

    private func evaluate(_ points: UInt32) -> SIMD16<Float> {
        var answers = SIMD16<Float>.zero
        let state = withSampler { sample, context in
            loom_shader_run(worker.id, changes, registers, registers.count * 4, points, &answers, 16, sample, context)
        }
        guard state == LOOM_BRIDGE_DONE else { return .zero }
        changes = 0
        return answers
    }

    public func run() -> SIMD4<Float> {
        let v = evaluate(1)
        return SIMD4(v[0], v[4], v[8], v[12])
    }

    public func run(_ points: SIMDMask<SIMD4<Int32>>) -> (x: SIMD4<Float>, y: SIMD4<Float>, z: SIMD4<Float>, w: SIMD4<Float>) {
        let mask = SIMD4<UInt32>.zero.replacing(with: SIMD4(1, 2, 4, 8), where: points).wrappedSum()
        let v = evaluate(mask)
        return (v.lowHalf.lowHalf, v.lowHalf.highHalf, v.highHalf.lowHalf, v.highHalf.highHalf)
    }

    package static func workload(_ packed: [Float], width: Int, height: Int, size: SIMD2<Float>) -> (count: Int, boxes: Double, covered: Double) {
        let work = loom_shader_workload(packed, packed.count, width, height, size.x, size.y)
        return (work.count, work.boxes, work.covered)
    }

    package static func drawRecords(_ packed: [Float], fragment: LoomShaderMachine?, width: Int, size: SIMD2<Float>,
                                    arguments: [SIMD4<Float>], time: Float, texture: [UInt8] = [], columns: Int = 0, linear: Bool = false, allowNonFiniteArguments: Bool = false,
                                    covers: Bool = true, into bgra: inout [UInt8]) -> Bool {
        guard !packed.isEmpty, packed.count.isMultiple(of: 20), packed.count / 20 <= LoomShaderCode.maxAppInstances,
              (1...16_384).contains(width), !bgra.isEmpty, bgra.count <= 64 << 20, bgra.count.isMultiple(of: width * 4) else { return false }
        var params = [time]
        for v in arguments.prefix(8) { params.append(contentsOf: [v.x, v.y, v.z, v.w]) }
        let capacity = bgra.count
        func draw(_ sample: LoomShaderSample?, _ context: UInt64) -> Bool {
            loom_shader_records(fragment?.worker.id ?? 0, size.x, size.y, width, params, params.count, packed, packed.count,
                                texture, texture.count, columns, linear, allowNonFiniteArguments, covers, &bgra, capacity, sample, context) == LOOM_BRIDGE_DONE
        }
        guard let fragment else { return draw(nil, 0) }
        return fragment.kind == .instance && fragment.cost.isFinite && fragment.withSampler(draw)
    }
}
