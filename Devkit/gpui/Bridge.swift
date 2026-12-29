import Foundation
import Metal

@objc(LoomGPUIMetal)
final class MetalBridge: ValueTransformer {
    override func transformedValue(_ value: Any?) -> Any? {
        guard let input = value as? [Any], let operation = input.first as? String,
              operation == "glass" || operation == "glassWarm" else { return nil }
        return glass(input, warming: operation == "glassWarm")
    }

    private func glass(_ input: [Any], warming: Bool) -> Bool {
        if input.count == 1 { return MTLCreateSystemDefaultDevice() != nil }
        guard warming || Thread.isMainThread, input.count == 4, let commands = input[1] as? MTLCommandBuffer,
              let frame = input[2] as? MTLTexture, let program = input[3] as? Data else { return false }
        return withExtendedLifetime((commands, frame)) {
            let submit = warming ? loom_gpui_glass_warm_submit : loom_gpui_glass_submit
            return submit(UInt(bitPattern: ObjectIdentifier(commands)), UInt(bitPattern: ObjectIdentifier(frame)), program as CFData)
        }
    }
}
