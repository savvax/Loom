#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomNavigation

public enum LoomHostedKeyframes {
    public static let strokeMaskName = LoomHostedKeyframePlan.strokeMaskName

    @discardableResult
    public static func run(_ value: Value, on layer: SimpleLayer, key: String, timing: LoomTiming? = nil, color: ((Double) -> LoomColor)? = nil, completion: (() -> Void)? = nil) -> Bool {
        let gradient = layer as? LoomGradientLayer
        let surface: LoomHostedSurface = gradient.map { LoomHostedSurface.gradient(stops: $0.colors?.count) } ?? (layer is LoomShapeLayer ? .shape : .plain)
        guard let plan = LoomHostedKeyframePlan(value, on: surface, colored: color != nil) else { return false }
        if let gradient { plan.applyGradient(end: { gradient.endPoint = $0 }, stops: { gradient.locations = $0.map { NSNumber(value: $0) } }) }
        let stroke = plan.strokeMask { strokeMask($0, on: layer) }
        guard stroke.valid else { return false }
        let mask = stroke.mask
        let now = LoomHostMotion.now(), timeline = timing ?? plan.timeline
        let begin = plan.startsLater ? (plan.frames.since ?? now) + plan.frames.delay : now
        for (index, channel) in plan.channels.enumerated() {
            let host: SimpleLayer = channel.track == "strokeEnd" ? (mask ?? layer) : layer
            let values = values(channel.samples, color: color)
            var run = LoomLayerRun(channel.keyPath, values: values, begin: begin, duration: plan.frames.duration,
                                   sample: LoomRunCurves.samples(plan.frames, count: values.count, track: channel.track, timeline: timeline))
            run.additive = channel.additive
            (run.fillsBefore, run.fillsAfter, run.removes) = (plan.startsLater, plan.keeps, !plan.keeps)
            if index == plan.channels.count - 1, let completion { run.completion = { _ in completion() } }
            LoomLayerRuns.of(host).add(run, forKey: plan.name(of: channel, key: key))
        }
        guard let mask else { return true }
        layer.mask = mask
        guard let lifetime = plan.strokeMaskLifetime else { return true }
        var expiry = LoomLayerRun(LoomRunProperty.expiry, values: [], begin: now, duration: lifetime)
        expiry.completion = { [weak layer, weak mask] _ in
            guard let layer, let mask, layer.mask === mask else { return }
            layer.mask = nil
        }
        LoomLayerRuns.of(layer).add(expiry, forKey: LoomRunProperty.expiry)
        return true
    }

    private static func values(_ samples: LoomHostedKeyframePlan.Samples, color: ((Double) -> LoomColor)?) -> [LoomRunValue] {
        switch samples {
        case let .numbers(numbers): return numbers.map { .number(CGFloat($0)) }
        case let .points(points): return points.map { .plain(.point($0)) }
        case let .sizes(sizes): return sizes.map { .plain(.size($0)) }
        case let .transforms(transforms): return transforms.map { .plain(.transform($0)) }
        case let .colors(progress): return color.map { make in progress.map { .plain(.color(make($0))) } } ?? []
        case let .stops(stops): return stops.map { .plain(.numbers($0)) }
        }
    }

    private static func strokeMask(_ stroke: LoomHostedKeyframePlan.Stroke, on layer: SimpleLayer) -> LoomShapeLayer? {
        guard layer.mask == nil || layer.mask?.name == strokeMaskName, layer.bounds.width > 0, let path = LoomShapePath(data: stroke.path) else { return nil }
        let scale = stroke.scale(width: layer.bounds.width)
        let shape = LoomShapeLayer()
        shape.name = strokeMaskName
        shape.frame = CGRect(origin: .zero, size: layer.bounds.size)
        shape.path = path.scaled(by: scale)
        shape.fillColor = nil
        shape.strokeColor = .black
        shape.lineWidth = CGFloat(stroke.lineWidth) * scale
        shape.lineCap = .round
        shape.lineJoin = .round
        return shape
    }
}

public extension LoomHostedKeyframes {
    static func clip(_ layer: SimpleLayer, size: CGSize, style: LoomRecord) {
        guard let plan = LoomHostedClipPlan(style, size: size) else { return }
        let mask = (layer.mask as? LoomShapeLayer).flatMap { $0.name == LoomHostedClipPlan.maskName ? $0 : nil } ?? LoomShapeLayer()
        mask.name = LoomHostedClipPlan.maskName
        let path = LoomShapePath(rounded: CGRect(origin: .zero, size: size), corners: plan.corners)
        if path == mask.path && plan.duration > 0 { return }
        let from = mask.shownPath
        mask.removeAnimation(forKey: "path")
        mask.path = path
        if layer.mask !== mask { layer.mask = mask }
        guard let from, from != path, let curve = plan.curve else { return }
        LoomLayerRuns.of(mask).add(LoomLayerRun(curve, "path", from: .path(from), to: .path(path), at: LoomHostMotion.now()), forKey: "path")
    }

    static func transition(_ spec: LoomRecord, on layer: SimpleLayer, key: String) {
        guard let fade = LoomHostedFade(spec) else { return }
        let timing = fade.timing ?? .named("linear")
        let frames = LoomKeyframes(values: [:], duration: fade.duration, timing: timing)
        let still = LoomLayerRaster.snapshot(layer)
        let parts = [0, 1].map { LoomRunValue.fade(LoomLayerFade(image: still?.image, frame: still?.frame ?? .null, part: $0)) }
        LoomLayerRuns.of(layer).add(LoomLayerRun(LoomRunProperty.transition, values: parts, begin: LoomHostMotion.now(), duration: fade.duration,
                                                 sample: LoomRunCurves.samples(frames, count: 2, track: "fade", timeline: nil)), forKey: key)
    }

    static func sequence(_ spec: LoomRecord, frames: [LoomPixelImage], on layer: SimpleLayer, key: String) {
        layer.removeAnimation(forKey: key)
        guard let pictures = LoomHostedPictures(spec, count: frames.count) else { layer.contents = nil; return }
        layer.contents = frames[pictures.shown]
        guard let playback = pictures.playback else { return }
        var run = LoomLayerRun("contents", values: frames.map { .image($0) }, begin: playback.since ?? LoomHostMotion.now(), duration: playback.duration)
        run.discrete = true
        run.repeats = playback.repeats
        run.removes = !playback.repeats
        run.offset = playback.offset ?? 0
        LoomLayerRuns.of(layer).add(run, forKey: key)
    }
}

extension LoomNativeMotion {
    private static let exitEnd = "loom.retired"

    private static func isFlipped(_ view: LoomHostView) -> Bool { view.superview?.isFlipped ?? true }

    func appear(_ view: LoomHostView, springPivot: () -> CGPoint?) {
        guard let enter, let layer = view.layer else { return }
        if let curve = enter.slide { layer.apply(curve, keyPath: "position", from: enter.offset(in: view.bounds.size, flipped: Self.isFlipped(view)), to: CGPoint.zero, key: Self.appearKey, additive: true) }
        if let curve = enter.scale {
            let from = Self.scaledTransform(enter.factor, size: layer.bounds.size, anchor: layer.anchorPoint, pivot: enter.growsFromPivot ? springPivot() : nil)
            layer.apply(curve, keyPath: "transform", from: from, to: layer.affineTransform, key: Self.appearKey)
        }
        if let curve = enter.fade { layer.apply(curve, keyPath: "opacity", from: 0, to: layer.opacity, key: Self.appearOpacityKey) }
    }

    func leave(_ view: LoomHostView, completion: @escaping () -> Void) {
        guard let layer = view.layer, let exit else { return completion() }
        if let curve = exit.slide { layer.apply(curve, keyPath: "position", from: CGPoint.zero, to: exit.offset(in: view.bounds.size, flipped: Self.isFlipped(view)), key: Self.retireSlideKey, removeOnCompletion: false, additive: true) }
        if let curve = exit.fade { layer.apply(curve, keyPath: "opacity", from: layer.shownOpacity, to: 0, key: Self.retireKey, removeOnCompletion: false) }
        if let curve = exit.scale {
            layer.apply(curve, keyPath: "transform", from: layer.affineTransform, to: Self.scaledTransform(exit.factor, size: layer.bounds.size, anchor: layer.anchorPoint), key: Self.retireScaleKey, removeOnCompletion: false)
        }
        var end = LoomLayerRun(LoomRunProperty.expiry, values: [], begin: LoomHostMotion.now(), duration: exit.duration)
        end.completion = { [weak layer] _ in
            for key in Self.exitKeys { layer?.removeAnimation(forKey: key) }
            completion()
        }
        LoomLayerRuns.of(layer).add(end, forKey: Self.exitEnd)
    }

    static func move(_ view: LoomHostView, to frame: CGRect, curve: LoomCurve?) { LoomViewSlot(view).move(to: frame, curve: curve) }

    static func stay(_ view: LoomHostView) {
        if view.wantsLayer { view.layer?.removeAnimation(forKey: exitEnd) }
    }
}
#endif
