import CLoomBridge
import LoomBridge

package enum LoomPlacedSprites {
    package typealias Job = (fragment: LoomShaderMachine, placer: LoomShaderMachine, count: Int, arguments: [SIMD4<Float>])

    package static func draw(_ jobs: [Job], size: SIMD2<Float>, width: Int, height: Int, time: Float,
                             front: Bool, bgra: Bool, into pixels: inout [UInt8]) -> Bool {
        guard jobs.allSatisfy({ $0.arguments.count == 8 }) else { return false }
        let records = jobs.map { LoomShaderSprites(fragment: $0.fragment.worker.id, placer: $0.placer.worker.id, count: $0.count) }
        let arguments = jobs.flatMap(\.arguments)
        let bytes = pixels.count
        return withExtendedLifetime(jobs) {
            loom_shader_sprites(records, records.count, arguments, arguments.count * 4, width, height, size.x, size.y, time,
                                front, bgra, &pixels, bytes) == LOOM_BRIDGE_DONE
        }
    }
}
