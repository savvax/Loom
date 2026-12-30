import LoomCompiler
@testable import LoomCore
import XCTest

final class ShaderBridgeTests: XCTestCase {
    func testSamplerMayRunAnotherMachine() throws {
        let program = try LoomShaderLanguage.compile("LOOM_FILL(s) { return inputs.sample0(position); }", name: "s")
        let outer = try LoomShaderMachine(program), inner = try LoomShaderMachine(program)
        inner.sampler = { _, _, _ in SIMD4(1, 2, 3, 4) }
        outer.sampler = { _, _, _ in inner.run() }
        XCTAssertEqual(outer.run(), SIMD4(1, 2, 3, 4))
    }

    func testSamplersStaySeparateBeyondTheFirstTable() throws {
        let program = try LoomShaderLanguage.compile("LOOM_FILL(s) { return inputs.sample0(position); }", name: "s")
        let machines = try (0..<70).map { i in
            let m = try LoomShaderMachine(program)
            m.sampler = { _, _, _ in SIMD4(repeating: Float(i)) }
            return m
        }
        for (i, m) in machines.enumerated() { XCTAssertEqual(m.run(), SIMD4(repeating: Float(i))) }
    }
}
