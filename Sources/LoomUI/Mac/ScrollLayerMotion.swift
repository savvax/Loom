import Foundation
import LoomCore
import LoomCoreAnimation
import LoomCoreAnimationCA

extension LoomLayerScrolling {
    static let glideKey = LoomRowMotionRuntimePlan.glideKey
}

public struct LoomGlidePath {
    public let times: [CFTimeInterval], offsets: [CGFloat], content: CALayer
}

extension LoomRowPins {
    func transform(for element: Element) -> LoomPluginTransform? {
        shift(for: element).map { LoomPluginLayerPose.scale(x: 1, y: 1, movedBy: CGPoint(x: 0, y: $0)) }
    }

    func hitTransform(for element: Element) -> LoomPluginTransform? { transform(for: element) }

    static func flightPath(of scroll: Element, page: LoomRustPage?) -> LoomGlidePath? {
        let key = "loom.scroll.jump"
        guard let content = page?.jumpLayer(scroll), let animation = content.animation(forKey: key) else { return nil }
        let end = animation.beginTime + animation.duration
        return LoomRowMotion.verticalFlight(on: content, key: key) { from, begin, progress in
            let track = LoomScrollFlightTiming.pinTrack(from: from, begin: begin, end: end, progress: progress)
            return LoomGlidePath(times: track.times, offsets: track.offsets, content: content)
        }
    }

    func apply(_ step: LoomRowPinState.Step, in view: LoomView, direct: Bool, scrolling: Bool, glide: LoomGlidePath?,
               frames: (LoomGlidePath) -> (times: [TimeInterval], values: [CGFloat])) {
        let pin = view.rustPage?.pinnedLayer(of: step.element)
        if !view.rustDeferredLayout, step.moved { pin?.placePin(step.shift) }
        let track = glide.map(frames), hopKey = "loom.rowPin.hop"
        for layer in view.rowPinLayers(step.element) {
            if direct {
                for key in layer.animationKeys() ?? [] where ((step.moved || scrolling && key != hopKey) && key.hasPrefix("loom.rowPin.")) || key == "position" || key == "position.y" { layer.removeAnimation(forKey: key) }
            }
            if let hop = step.hop {
                let animation = LoomRowMotion.slide(from: CGPoint(x: 0, y: hop), duration: LoomRowPinPlan.hopDuration, timing: LoomCurve.timingFunction(LoomView.scrollTiming))
                layer.add(animation, forKey: hopKey)
            }
            if let glide, let track { follower.follow(layer, times: track.times, values: track.values, base: step.shift, content: glide.content) }
            else { follower.stop(layer) }
        }
    }
}

extension LoomView {
    func rowPinLayers(_ element: Element) -> [CALayer] {
        [rustScrollSurface ? nil : element.renderObject as? CALayer, rustPage?.pinnedLayer(of: element)].compactMap { $0 } + hostedLayers(in: element)
    }

    func hostedLayers(in element: Element) -> [CALayer] {
        guard !natives.isEmpty else { return [] }
        return natives.compactMap { id, control in
            guard let owner = renderer.controls[id], owner === element || owner.isDescendant(of: element) || rustPage?.isPinned(id, by: element) == true else { return nil }
            return control.view.layer
        }
    }
}

extension LoomGlideFollower {
    @discardableResult
    public func follow(_ layer: CALayer, path: LoomGlidePath, origin: CGFloat = 0, kinks: [CGFloat], base: CGFloat, position: (CGFloat) -> CGFloat?) -> Outcome {
        let (times, values) = LoomGlideFollow.keyframes(times: path.times, offsets: path.offsets, origin: origin, kinks: kinks, base: base, position: position)
        return follow(layer, times: times, values: values, base: base, content: path.content)
    }
}

extension CALayer {
    func placePin(_ shift: CGFloat) { if transform.m42 != shift { transform = CATransform3DMakeTranslation(0, shift, 0) } }

    static let listMoveEntrance = "loom.listMove.enter"

    func fadeInListMove(curve: LoomCurve) {
        if (animation(forKey: "appear") as? CABasicAnimation)?.keyPath == "opacity" {
            removeAnimation(forKey: "appear")
        }
        let fade = curve.animation(keyPath: "opacity", from: 0, to: opacity)
        fade.beginTime = convertTime(CACurrentMediaTime(), from: nil)
        add(fade, forKey: CALayer.listMoveEntrance)
    }
}

extension LoomView {
    var screenRate: Int? { window?.screen?.loomMaximumFramesPerSecond }
    public var displayRate: Int? { screenRate }

    public func isGliding(_ e: Element) -> Bool { rustScrollSurface && layerScroll?.glide.element === e && layerScroll?.glide.owned == true }

    public func animatedScrollOffset(of e: Element) -> CGFloat? {
        rustScrollSurface ? rustPage?.jump(e).map { CGFloat($0.value) } : nil
    }

    public func scrollContentLayers(of e: Element) -> [CALayer] {
        rustScrollSurface ? rustPage?.jumpLayers(e) ?? [] : []
    }
}

extension CAAnimation {
    static func fastFrames(screenRate: Int) -> LoomFrameRatePreference? {
        guard #available(macOS 12.0, *) else { return nil }
        return .fast(screenRate: Float(screenRate), lowPower: LoomFramePacing.lowPower)
    }

    func request(_ rate: LoomFrameRatePreference?) {
        if #available(macOS 12.0, *), let rate { preferredFrameRateRange = rate.range }
    }
}

extension ScrollLayer {
    static func flight(_ displacement: CGFloat, _ begin: Double, _ duration: Double, _ timing: LoomTiming?, _ screenRate: Int) -> CABasicAnimation {
        let a: CABasicAnimation
        if let timing {
            a = CABasicAnimation(keyPath: "position")
            a.timingFunction = LoomCurve.timingFunction(timing)
        } else {
            let params = LoomScrollFlightTiming.criticalSpring(duration: duration)
            let spring = CASpringAnimation("position", mass: params.mass, stiffness: params.stiffness, damping: params.damping, seconds: duration)
            spring.initialVelocity = params.initialVelocity
            a = spring
        }
        (a.fromValue, a.toValue) = (NSValue(point: CGPoint(x: 0, y: displacement)), NSValue(point: .zero))
        (a.isAdditive, a.beginTime, a.duration) = (true, begin, duration)
        a.request(CAAnimation.fastFrames(screenRate: screenRate))
        return a
    }
}

final class LoomRustScrollBars {
    private struct Bar {
        weak var element: Element?
        let layer = ScrollLayer(), holder = CALayer()
        var last: ObjectIdentifier?, place = CGPoint.zero

        init(_ element: Element) {
            self.element = element
            holder.anchorPoint = .zero
            holder.masksToBounds = true
            holder.actions = ["position": NSNull(), "bounds": NSNull()]
            holder.addSublayer(layer.indicator)
        }

        var isShown: Bool { layer.indicator.opacity > 0 || layer.indicatorExpanded || layer.indicator.animation(forKey: "flash") != nil }
    }

    private unowned let page: LoomRustPage, view: LoomView
    private let root: CALayer
    private var bars: [Bar] = []

    init(_ page: LoomRustPage, in view: LoomView, over root: CALayer) { (self.page, self.view, self.root) = (page, view, root) }

    func bar(of element: Element) -> ScrollLayer? {
        guard element.kind == .scroll, element.style.scrollIndicators, page.isScrolling(element) else { return nil }
        if let known = bars.first(where: { $0.element === element }) { return known.layer }
        bars.append(Bar(element))
        update(bars.count - 1, element)
        attach(bars.count - 1, element)
        return bars.last?.layer
    }

    func show(afterStep: Bool) {
        for index in bars.indices.reversed() {
            guard bars[index].isShown, let element = bars[index].element, page.isScrolling(element) else {
                bars.remove(at: index).holder.removeFromSuperlayer()
                continue
            }
            update(index, element)
            if afterStep || bars[index].holder.superlayer == nil { attach(index, element) } else { move(index) }
        }
    }

    func leave() {
        for bar in bars { bar.holder.removeFromSuperlayer() }
        bars = []
    }

    private func update(_ index: Int, _ element: Element) {
        let layer = bars[index].layer, insets = element.styleScrollerInsets ?? (view.scrollerInsets.top, view.scrollerInsets.bottom)
        layer.contentsScale = view.renderer.scale
        layer.scrollerInsets = NSEdgeInsets(top: insets.top, left: 0, bottom: insets.bottom, right: 0)
        layer.chromeInsets = NSEdgeInsets(top: element.contentInsetTop, left: 0, bottom: element.contentInsetBottom, right: 0)
        layer.showsIndicator = element.style.scrollIndicators
        layer.configure(element, theme: view.theme)
        layer.placeIndicator(offset: element.scrollOffset, contentSize: element.contentSize, viewport: element.frame.size)
    }

    private func attach(_ index: Int, _ element: Element) {
        let holder = bars[index].holder
        guard let frame = page.shownFrame(of: element), let last = page.lastLayer(of: element), let parent = last.superlayer else { return holder.removeFromSuperlayer() }
        if holder.superlayer !== parent || bars[index].last != ObjectIdentifier(last) {
            LoomLayerTransaction.begin(animated: false)
            parent.insertSublayer(holder, above: last)
            LoomLayerTransaction.commit()
            bars[index].last = ObjectIdentifier(last)
        }
        let place = parent.convert(frame, from: root), origin = parent.bounds.origin
        if holder.bounds.size != place.size { holder.bounds.size = place.size }
        bars[index].place = CGPoint(x: place.minX - origin.x, y: place.minY - origin.y)
        move(index)
    }

    private func move(_ index: Int) {
        let holder = bars[index].holder, place = bars[index].place
        guard let origin = holder.superlayer?.bounds.origin else { return }
        let position = CGPoint(x: origin.x + place.x, y: origin.y + place.y)
        if holder.position != position { holder.position = position }
    }
}
