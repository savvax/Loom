#if (DEBUG || LOOM_BENCH) && os(macOS)
import AppKit
import LoomCore

public enum LoomHeadless {
    public static let enabled = ProcessInfo.processInfo.environment["LOOM_HEADLESS"] == "1"
    public static let scale: CGFloat = 2
    public static let frame = CGRect(x: 0, y: 0, width: 1080, height: 800)
    private static let device = MTLCreateSystemDefaultDevice()
    private static let queue = device?.makeCommandQueue()

    public static func start() {
        guard enabled else { return }
        LoomFrameClock.assumeVisible = true
        LoomFrameClock.benchRate = 60
    }

    public static func image(of window: NSWindow) -> CGImage? {
        guard let root = window.contentView?.layer else { return nil }
        window.displayIfNeeded()
        display(root)
        LoomLayerTransaction.flush()
        return composed(window, layers: layers(root))
    }

    private static func display(_ layer: CALayer) {
        layer.displayIfNeeded()
        layer.sublayers?.forEach(display)
    }

    private static func composed(_ window: NSWindow, layers: CGImage?) -> CGImage? {
        guard let content = window.contentView, let layers else { return nil }
        let bounds = CGRect(origin: .zero, size: content.bounds.size)
        let frame = CGRect(x: 0, y: 0, width: window.frame.width, height: max(window.frame.height, bounds.height))
        return LoomRaster.image(in: frame, scale: scale, flipped: false, space: LoomRasterSpace.sRGB) { context in
            context.setFillColor(window.backgroundColor.cgColor)
            context.fill(frame)
            context.draw(layers, in: bounds)
        }
    }

    private static func pixels(_ size: CGSize) -> (width: Int, height: Int) {
        (Int((size.width * scale).rounded()), Int((size.height * scale).rounded()))
    }

    private static func layers(_ root: CALayer) -> CGImage? {
        guard #available(macOS 10.14, *) else { return nil }
        let side = pixels(root.bounds.size)
        guard side.width > 0, side.height > 0, let device, let queue, let copy = LoomLayerCopy(root, presentation: true)?.make() else { return nil }
        guard let texture = LoomElementCapture.clearedTexture(width: side.width, height: side.height, mipmapped: false, device: device, queue: queue) else { return nil }
        LoomLayerTransaction.begin(animated: false)
        copy.anchorPoint = .zero
        copy.position = .zero
        copy.transform = CATransform3DMakeScale(scale, scale, 1)
        let canvas = LoomActionlessCALayer()
        canvas.bounds = CGRect(x: 0, y: 0, width: side.width, height: side.height)
        canvas.anchorPoint = .zero
        canvas.addSublayer(copy)
        let renderer = CARenderer(mtlTexture: texture, options: [kCARendererColorSpace: LoomRasterSpace.sRGB, kCARendererMetalCommandQueue: queue])
        renderer.submitCapture(canvas, flushAfterDetach: false)
        let stagingDescriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: side.width, height: side.height, mipmapped: false)
        stagingDescriptor.usage = .shaderRead
        stagingDescriptor.storageMode = .managed
        let rowBytes = LoomBitmap.rowBytes(side.width)
        guard let staging = device.makeTexture(descriptor: stagingDescriptor),
              let total = LoomTexturePixels.bufferSize(height: side.height, bytesPerRow: rowBytes),
              let drained = queue.makeCommandBuffer(),
              let blit = drained.makeBlitCommandEncoder() else { return nil }
        blit.copy(from: texture, sourceSlice: 0, sourceLevel: 0, sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                  sourceSize: MTLSize(width: side.width, height: side.height, depth: 1),
                  to: staging, destinationSlice: 0, destinationLevel: 0, destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0))
        blit.synchronize(resource: staging)
        blit.endEncoding()
        drained.commit()
        drained.waitUntilCompleted()
        guard drained.status == .completed else { return nil }
        var pixels = [UInt8](repeating: 0, count: total)
        staging.getBytes(&pixels, bytesPerRow: rowBytes, from: MTLRegionMake2D(0, 0, side.width, side.height), mipmapLevel: 0)
        LoomTexturePixels.flipRowsVertically(&pixels, width: side.width, height: side.height, bytesPerRow: rowBytes)
        guard let provider = CGDataProvider(data: Data(pixels) as CFData) else { return nil }
        return CGImage(width: side.width, height: side.height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: rowBytes,
                       space: LoomRasterSpace.sRGB, bitmapInfo: CGBitmapInfo(rawValue: LoomBitmap.bgra),
                       provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    }
}
#endif
