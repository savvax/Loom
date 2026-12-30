import CLoomBridge
import Foundation
import LoomCore

enum LoomShaderChainPlan {
    static func draws(_ passes: [LoomShaderPass], width: Int, height: Int, size: CGSize, scale: CGFloat) -> [(step: LoomShaderChainDraw, blur: [Float]?)] {
        guard !passes.isEmpty else { return [] }
        let input = passes.map { pass in
            let within = pass.within ?? .zero
            let flags = (pass.name != nil ? LOOM_SHADER_CHAIN_SHADER : 0) | (pass.extendsEdges ? LOOM_SHADER_CHAIN_EXTENDS : 0)
                | (pass.linearLight ? LOOM_SHADER_CHAIN_LINEAR : 0) | (pass.within != nil ? LOOM_SHADER_CHAIN_WITHIN : 0)
            return LoomShaderChainPass(scale: (pass.scale, pass.scaleY), radius: (pass.radius, pass.radiusY),
                                       within: (within.x, within.y, within.z, within.w), flags: flags)
        }
        let length = Int(LOOM_SHADER_CHAIN_UNIFORM)
        var draws: [LoomShaderChainDraw] = []
        var uniforms = [Float](repeating: 0, count: passes.reduce(0) { $0 + ($1.name == nil ? 2 : 0) } * length)
        func plan(_ capacity: Int) -> Int {
            draws = .init(repeating: .init(), count: capacity)
            return loom_shader_chain_plan(input, input.count, width, height, Double(size.width), Double(size.height), Double(scale),
                                          &draws, capacity, &uniforms, uniforms.count)
        }
        var count = plan(input.count * 4 + 1)
        if count > draws.count { count = plan(count) }
        var used = 0
        return draws.prefix(count).map { step in
            guard step.kind == Int(LOOM_SHADER_CHAIN_BLUR) else { return (step, nil) }
            defer { used += length }
            return (step, Array(uniforms[used ..< used + length]))
        }
    }
}
