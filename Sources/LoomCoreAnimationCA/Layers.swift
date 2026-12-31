import Foundation
import LoomCore
import LoomGeometry
import LoomCoreAnimation
import QuartzCore

open class LoomActionlessCALayer: CALayer {
    open override func action(forKey event: String) -> CAAction? { NSNull() }
}

open class LoomActionlessShape: CAShapeLayer {
    open override func action(forKey event: String) -> CAAction? { NSNull() }
}

open class LoomActionlessGradient: CAGradientLayer {
    open override func action(forKey event: String) -> CAAction? { NSNull() }
}

public final class LoomWallpaperPart: LoomActionlessCALayer {}

public final class LoomWallpaperLinear: LoomActionlessGradient {}

public final class LoomWallpaperLayer: LoomActionlessCALayer {
    public var phase: Int?

    public override init() {
        super.init()
        contentsGravity = .resize
    }

    public override init(layer: Any) {
        super.init(layer: layer)
    }

    public required init?(coder: NSCoder) { fatalError() }

    public var linear: LoomWallpaperLinear? {
        sublayers?.first(where: { $0 is LoomWallpaperLinear }) as? LoomWallpaperLinear
    }
}

public enum LoomPlaneLayer {
    public static func make() -> CALayer {
        let layer = CALayer()
        layer.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull()]
        return layer
    }
}

public enum LoomBlur {
    public static let keyPath = LoomBlurFilter.keyPath
    public static let animationKey = "loom.blur"
    public static let keyframeKey = "loom.kf.blur"

    public static func filter(_ radius: CGFloat) -> NSObject { LoomBlurFilter.make(radius) }

    public static func radius(_ layer: CALayer) -> CGFloat {
        guard layer.filters?.isEmpty == false, let n = layer.value(forKeyPath: keyPath) as? NSNumber else { return 0 }
        return CGFloat(n.doubleValue)
    }

    public static func shownRadius(_ layer: CALayer) -> CGFloat {
        guard layer.animation(forKey: animationKey) != nil || layer.animation(forKey: keyframeKey) != nil, let p = layer.presentation() else { return radius(layer) }
        return radius(p)
    }

    public static func basic(from: CGFloat, to: CGFloat, duration: Double, timing: CAMediaTimingFunction) -> CABasicAnimation {
        let a = CABasicAnimation(keyPath, from: NSNumber(value: Double(from)), to: NSNumber(value: Double(to)), seconds: duration, curve: timing)
        return a
    }
}

public final class LoomVariableBlur {
    public static let layerName = "loom.variableBlur"
    public static let maskSourceName = "mask_source"
    public static let backdropClass: CALayer.Type? = NSClassFromString("CABackdropLayer") as? CALayer.Type

    public static func filter(_ name: String) -> NSObject? {
        guard let cls = NSClassFromString("CAFilter"), let object = cls as AnyObject as? NSObjectProtocol else { return nil }
        for selector in [Selector(("filterWithType:")), NSSelectorFromString("filterWithName:")] where object.responds(to: selector) {
            if let result = object.perform(selector, with: name)?.takeUnretainedValue() as? NSObject {
                return result
            }
        }
        return nil
    }

    public let layer: CALayer
    public let radius: CGFloat
    public let maskSource: CALayer?
    private var maskKey: (any Equatable)?
    private var mask: CGImage?

    public init?(radius: CGFloat, delegate: CALayerDelegate) {
        guard let cls = LoomVariableBlur.backdropClass else { return nil }
        layer = cls.init()
        layer.name = LoomVariableBlur.layerName
        layer.anchorPoint = .zero
        layer.delegate = delegate
        self.radius = radius
        if #available(macOS 26.0, *) {
            let source = CALayer()
            source.name = LoomVariableBlur.maskSourceName
            source.anchorPoint = .zero
            source.delegate = delegate
            layer.addSublayer(source)
            maskSource = source
        } else {
            maskSource = nil
        }
        applyFilter()
    }

    private func applyFilter() {
        guard let blur = LoomVariableBlur.filter("variableBlur") else { return }
        blur.setValue(radius, forKey: "inputRadius")
        blur.setValue(true, forKey: "inputNormalizeEdges")
        if maskSource != nil {
            blur.setValue(LoomVariableBlur.maskSourceName, forKey: "inputSourceSublayerName")
        } else {
            guard let mask else { return }
            blur.setValue(mask, forKey: "inputMaskImage")
        }
        LoomLayerTransaction.still {
            layer.filters = [blur]
        }
    }

    public func updateMask<Key: Equatable>(_ key: Key, makeImage: () -> CGImage?) {
        guard key != (maskKey as? Key) else { return }
        maskKey = key
        mask = makeImage()
        if let maskSource {
            maskSource.contents = mask
        } else {
            applyFilter()
        }
    }
}

public final class LoomBackdropDisplacement {
    public static let mapName = "loom.displacementMap"
    public let layer: CALayer
    private var amount: CGFloat?
    private var blur: CGFloat?

    public init?(delegate: CALayerDelegate) {
        guard let cls = LoomVariableBlur.backdropClass, LoomBackdropDisplacement.filter(amount: 0) != nil else { return nil }
        layer = cls.init()
        layer.anchorPoint = .zero
        layer.delegate = delegate
    }

    private static func filter(amount: CGFloat) -> NSObject? {
        guard let filter = LoomVariableBlur.filter("displacementMap") else { return nil }
        filter.setValue(mapName, forKey: "inputSourceSublayerName")
        filter.setValue(NSValue(point: CGPoint(x: 0.5, y: 0.5)), forKey: "inputOffset")
        filter.setValue(amount, forKey: "inputAmount")
        return filter
    }

    public func update(on host: CALayer, amount: CGFloat, blur: CGFloat, scale: CGFloat) {
        LoomLayerTransaction.still {
            if layer.superlayer !== host { host.addSublayer(layer) }
            if layer.bounds.size != host.bounds.size { layer.bounds = CGRect(origin: .zero, size: host.bounds.size) }
            if (layer.value(forKey: "scale") as? CGFloat) != scale { layer.setValue(scale, forKey: "scale") }
            if layer.rasterizationScale != scale { layer.rasterizationScale = scale }
            if self.blur != blur {
                self.blur = blur
                let gaussian = blur > 0 ? LoomVariableBlur.filter("gaussianBlur") : nil
                gaussian?.setValue(blur, forKey: "inputRadius")
                layer.filters = gaussian.map { [$0] }
            }
            if self.amount != amount {
                self.amount = amount
                host.filters = LoomBackdropDisplacement.filter(amount: amount).map { [$0] }
            }
        }
    }

    public func remove(from host: CALayer) {
        LoomLayerTransaction.still {
            layer.removeFromSuperlayer()
            host.filters = nil
        }
    }
}

public extension LoomStrokeCap {
    var layerCap: CAShapeLayerLineCap {
        switch self {
        case .butt: return .butt
        case .round: return .round
        case .square: return .square
        }
    }
}

public extension LoomStrokeJoin {
    var layerJoin: CAShapeLayerLineJoin {
        switch self {
        case .miter: return .miter
        case .round: return .round
        case .bevel: return .bevel
        }
    }
}

public enum LoomVectorLayerTools {
    public static func addSublayer(_ child: LoomHostLayer, to parent: LoomHostLayer) {
        guard let c = child.appKitLayer, let p = parent.appKitLayer else { return }
        p.addSublayer(c)
    }
}

public struct LoomSnapshotLayer {
    public let frame: CGRect
    private let layer: CALayer

    public init(_ layer: CALayer, frame: CGRect, presented: Bool = false) {
        self.frame = frame
        self.layer = presented ? layer.presentation() ?? layer : layer
    }

    public func draw(in ctx: CGContext, height: Int, union: CGRect, scale: CGFloat) {
        ctx.saveGState()
        ctx.translateBy(x: 0, y: CGFloat(height))
        ctx.scaleBy(x: scale, y: -scale)
        ctx.translateBy(x: frame.minX - union.minX, y: frame.minY - union.minY)
        ctx.scaleBy(x: frame.width / max(1, layer.bounds.width), y: frame.height / max(1, layer.bounds.height))
        ctx.translateBy(x: -layer.bounds.minX, y: -layer.bounds.minY)
        layer.render(in: ctx)
        ctx.restoreGState()
    }
}

public final class LoomCaptureHintPill {
    public static var visibleDuration: TimeInterval = LoomCaptureHintPlan.visibleDuration
    public let layer = CALayer()
    private let label = CALayer()
    private var hideWork: DispatchWorkItem?
    private var rendered: (text: String, scale: CGFloat, color: CGColor)?

    public init() {
        layer.zPosition = 10_000
        layer.masksToBounds = true
        layer.actions = ["position": NSNull(), "bounds": NSNull(), "contents": NSNull()]
        label.actions = ["position": NSNull(), "bounds": NSNull(), "contents": NSNull()]
        layer.addSublayer(label)
    }

    public var isShown: Bool { layer.superlayer != nil }

    public func show(_ text: String, ink: CGColor, frame: CGRect, label place: CGRect, in host: CALayer, placedIn reference: CALayer, scale: CGFloat, fill: CGColor, draw: (CGContext) -> Void) {
        render(text, size: place.size, scale: scale, ink: ink, draw: draw)
        LoomLayerTransaction.begin(animated: false)
        layer.backgroundColor = fill
        layer.cornerRadius = frame.height / 2
        layer.frame = host.convert(frame, from: reference)
        label.frame = place
        if layer.superlayer !== host { host.addSublayer(layer) }
        LoomLayerTransaction.commit()
        let fade = CABasicAnimation("opacity", from: layer.presentation()?.opacity ?? 0, to: 1, seconds: 0.15)
        layer.opacity = 1
        layer.add(fade, forKey: "fade")
        hideWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.fadeOut() }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + LoomCaptureHintPill.visibleDuration, execute: work)
    }

    public func hide() {
        hideWork?.cancel()
        hideWork = nil
        layer.removeAnimation(forKey: "fade")
        layer.removeFromSuperlayer()
    }

    private func fadeOut() {
        hideWork = nil
        LoomLayerTransaction.begin()
        CATransaction.setCompletionBlock { [weak self] in
            guard let self, self.hideWork == nil, self.layer.opacity == 0 else { return }
            self.layer.removeFromSuperlayer()
        }
        let fade = CABasicAnimation("opacity", from: 1, to: 0, seconds: 0.3)
        layer.opacity = 0
        layer.add(fade, forKey: "fade")
        LoomLayerTransaction.commit()
    }

    private func render(_ text: String, size: CGSize, scale: CGFloat, ink: CGColor, draw: (CGContext) -> Void) {
        if let rendered, rendered.text == text, rendered.scale == scale, rendered.color == ink { return }
        let pixelWidth = max(1, Int(size.width * scale))
        let pixelHeight = max(1, Int(size.height * scale))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: pixelWidth, height: pixelHeight, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return }
        context.scaleBy(x: scale, y: scale)
        draw(context)
        label.contents = context.makeImage()
        label.contentsScale = scale
        rendered = (text, scale, ink)
    }
}

public class LoomEmitterLayer: CAEmitterLayer {
    package var signature: Value = .null
    package var playing = true, spill: CGFloat = 0
    package var burstSeconds: Double?
    public override func action(forKey event: String) -> CAAction? { NSNull() }
}

private let loomDisabledLayerActions: NSDictionary = {
    let disabled = NSNull()
    return [
        "onOrderIn": disabled,
        "sublayers": disabled,
        "bounds": disabled,
        "frame": disabled,
        "background": disabled,
        "position": disabled,
        "contents": disabled,
        "backgroundColor": disabled,
        "border": disabled,
        "shadowOffset": disabled
    ] as NSDictionary
}()

public extension CAMediaTimingFunctionName {
    static let spring = Self(rawValue: "spring")
}

public extension CALayer {
    func disableActions() {
        setValue(loomDisabledLayerActions, forKey: "actions")
        removeAllAnimations()
    }

    func animateContents() {
        let animation = CABasicAnimation(keyPath: "contents")
        animation.duration = LoomLayerTrack.contentsDuration
        add(animation, forKey: animation.keyPath)
    }

    func apply(_ curve: LoomCurve, keyPath: String, from: Any? = nil, to: Any, key: String? = nil, removeOnCompletion: Bool = true, additive: Bool = false, completion: ((Bool) -> Void)? = nil) {
        let animation = curve.animation(keyPath: keyPath, from: from ?? (presentation() ?? self).value(forKeyPath: keyPath), to: to, additive: additive)
        animation.fillMode = .forwards
        animation.isRemovedOnCompletion = removeOnCompletion
        animation.delegate = completion.map(LoomAnimationCompletion.init)
        add(animation, forKey: key ?? keyPath)
    }

    package func animate(from: Any, to: Any, keyPath: String, timingFunction: CAMediaTimingFunctionName, duration: Double, removeOnCompletion: Bool = true, completion: ((Bool) -> Void)? = nil) {
        let kind: LoomCurve.Kind = timingFunction == .spring ? .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5) : .timing(timingFunction.rawValue)
        apply(LoomCurve(kind: kind, duration: duration, delay: 0), keyPath: keyPath, from: from, to: to, removeOnCompletion: removeOnCompletion, completion: completion)
    }

    func animateAlpha(from: CGFloat, to: CGFloat, duration: Double, timingFunction: CAMediaTimingFunctionName = .easeOut, removeOnCompletion: Bool = true, completion: ((Bool) -> Void)? = nil) {
        animate(from: Float(from), to: Float(to), keyPath: "opacity", timingFunction: timingFunction, duration: duration, removeOnCompletion: removeOnCompletion, completion: completion)
    }

    package func shakeSideways() {
        let distance = CGFloat(LoomShakeMotion.distance)
        shake(LoomShakeMotion.step, from: CGPoint(x: position.x - distance, y: position.y), to: CGPoint(x: position.x + distance, y: position.y))
    }

    package func shake(_ duration: Double, from: CGPoint, to: CGPoint) {
        let motion = CABasicAnimation("position", from: NSValue(point: from), to: NSValue(point: to), seconds: duration)
        motion.repeatCount = Float(LoomShakeMotion.repeats)
        motion.autoreverses = true
        add(motion, forKey: motion.keyPath)
    }
}
