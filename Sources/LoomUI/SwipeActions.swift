import AppKit
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore

public struct LoomRevealIcon {
    let layer: CALayer
    let size: CGSize
    let verticalOffset: CGFloat
    let setPlaying: (Bool) -> Void

    public init(layer: CALayer, size: CGSize, verticalOffset: CGFloat, setPlaying: @escaping (Bool) -> Void) {
        self.layer = layer
        self.size = size
        self.verticalOffset = verticalOffset
        self.setPlaying = setPlaying
    }
}

public typealias LoomRevealIconFactory = (_ action: String, _ color: CGColor, _ maxSide: CGFloat, _ displayScale: CGFloat) -> LoomRevealIcon?

struct LoomSwipeHeldEvent {
    let event: LoomInputEvent
    let point: CGPoint
}

private enum LoomSwipeProperty: String {
    case position
    case bounds
    case opacity
    case cornerRadius
    case transform
    case contentScale = "sublayerTransform.scale"
}

private extension LoomSwipeLayerUpdate {
    static let properties: [LoomSwipeProperty] = [.position, .bounds, .opacity, .cornerRadius, .transform, .contentScale]
    static let paths = ["", "position.x", "bounds.size.width", "transform.translation.x"]

    var target: LoomSwipeProperty { Self.properties[Int(property)] }
    var keyPath: String { path == 0 ? target.rawValue : Self.paths[Int(path)] }

    func set(on layer: CALayer) {
        switch target {
        case .position: layer.position = CGPoint(x: x, y: y)
        case .bounds: layer.bounds = CGRect(x: 0, y: 0, width: x, height: y)
        case .opacity: layer.opacity = Float(x)
        case .cornerRadius: layer.cornerRadius = x
        case .transform: layer.transform = CATransform3DMakeTranslation(x, 0, 0)
        case .contentScale: layer.setValue(NSNumber(value: x), forKeyPath: target.rawValue)
        }
    }

    func value(_ key: LoomSwipeKey) -> NSObject {
        if path != 0 { return NSNumber(value: key.x) }
        switch target {
        case .position: return NSValue(point: CGPoint(x: key.x, y: key.y))
        case .bounds: return NSValue(rect: CGRect(x: 0, y: 0, width: key.x, height: key.y))
        case .opacity, .cornerRadius: return NSNumber(value: Float(key.x))
        case .contentScale: return NSNumber(value: key.x)
        case .transform: return NSValue(caTransform3D: CATransform3DMakeTranslation(key.x, 0, 0))
        }
    }
}

struct LoomSwipeOption: Equatable, LoomSwipeOptionItem {
    var id: String
    var title: String
    var icon: String
    var color: CGColor
    var iconColor: CGColor
    var textColor: CGColor
    var destructive: Bool
    var fill: Bool
    var closeOnUpdate: Bool
    var animationGroup: String?

    init(_ fields: LoomSwipeOptionFields, theme: LoomTheme) {
        id = fields.id
        title = fields.title
        icon = fields.icon
        color = theme.color(fields.color, default: "accent")
        iconColor = theme.color(fields.iconColor, default: "white")
        textColor = theme.color(fields.textColor, default: "secondary")
        destructive = fields.destructive
        fill = fields.fill
        closeOnUpdate = fields.closeOnUpdate
        animationGroup = fields.animationGroup
    }

    var group: String { animationGroup ?? id }
}

extension LoomSwipeOptionLists {
    func options(direction: CGFloat, rightToLeft: Bool, theme: LoomTheme) -> [LoomSwipeOption] {
        options(direction: direction, rightToLeft: rightToLeft).map { LoomSwipeOption($0, theme: theme) }
    }
}

final class LoomSwipeButton {
    let option: LoomSwipeOption
    let slot = CALayer()
    let background = CALayer()
    let highlight = CALayer()
    let iconClip = CALayer()
    let icon = CALayer()
    let title = CALayer()
    let image: CGImage?
    let animatedIcon: LoomRevealIcon?
    let titleSize: CGSize
    var highlighted = false

    private static func darkened(_ color: CGColor, by factor: CGFloat) -> CGColor {
        let color = (NSColor(cgColor: color) ?? .black).usingColorSpace(.deviceRGB) ?? .black
        var h: CGFloat = 0, s: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        color.getHue(&h, saturation: &s, brightness: &b, alpha: &a)
        return NSColor(hue: h, saturation: s, brightness: max(0, min(1, b * factor)), alpha: a).cgColor
    }

    init(option: LoomSwipeOption, image: CGImage?, animatedIcon: LoomRevealIcon?, scale: CGFloat) {
        self.option = option
        self.image = image
        self.animatedIcon = animatedIcon
        let inside = image == nil && animatedIcon == nil
        let font = LoomFont.systemFont(ofSize: inside ? 13 : 11, weight: .medium)
        let (titleImage, size) = LoomSwipeButton.titleImage(option.title, font: font, color: inside ? option.iconColor : option.textColor, scale: scale)
        titleSize = size
        for l in [slot, background, highlight, iconClip, icon, title] {
            l.anchorPoint = .zero
            l.contentsScale = scale
            l.actions = LoomSwipeSession.noActions
            l.edgeAntialiasingMask = []
        }
        slot.anchorPoint = CGPoint(x: 0.5, y: 0.5)
        slot.allowsGroupOpacity = true
        background.backgroundColor = option.color
        highlight.backgroundColor = Self.darkened(option.color, by: 0.9)
        highlight.opacity = 0
        iconClip.masksToBounds = true
        if #available(macOS 10.15, *) {
            background.cornerCurve = .continuous
            highlight.cornerCurve = .continuous
            iconClip.cornerCurve = .continuous
        }
        icon.contents = image
        icon.contentsGravity = .resizeAspect
        if let animatedIcon { icon.addSublayer(animatedIcon.layer) }
        title.contents = titleImage
        title.contentsGravity = .resize
        slot.addSublayer(background)
        slot.addSublayer(highlight)
        iconClip.addSublayer(icon)
        slot.addSublayer(iconClip)
        slot.addSublayer(title)
    }

    var placed: LoomSwipeLayout.Button {
        let icon = animatedIcon.map { LoomSwipeLayout.Icon(size: $0.size, offset: $0.verticalOffset, fits: false) }
            ?? image.map { LoomSwipeLayout.Icon(size: CGSize(width: CGFloat($0.width) / slot.contentsScale, height: CGFloat($0.height) / slot.contentsScale)) }
        return LoomSwipeLayout.Button(titleSize: titleSize, icon: icon)
    }

    static func titleImage(_ text: String, font: LoomFont, color: CGColor, scale: CGFloat) -> (CGImage?, CGSize) {
        LoomDrawnLine(LoomCoreTextBackend.line(text, font: font, ink: color)).image(scale: scale)
    }
}

final class LoomSwipeSession: LoomRowSwipe<LoomSwipeOption> {
    static let noActions: [String: CAAction] = ["position": NSNull(), "bounds": NSNull(), "opacity": NSNull(), "sublayerTransform": NSNull(), "transform": NSNull(), "contents": NSNull(), "backgroundColor": NSNull(), "cornerRadius": NSNull(), "hidden": NSNull()]
    static let frameRate = LoomSwipeRun.frameRate

    weak var row: CALayer?
    let isHeld: Bool
    private(set) var buttons: [LoomSwipeButton]
    private let pills: Bool
    let container = CALayer()
    private let mount: LoomSwipeMount
    var containerFollowsRow: Bool { mount.strip_follows }
    var surfaceFollowsRow: Bool { mount.surface_follows }
    var surface: CALayer?
    var surfaceInset: CGFloat { mount.inset }
    let size: CGSize
    let scale: CGFloat
    var appliedOrigin: CGPoint = .zero
    weak var probeLayer: CALayer?
    var probeKey = ""
    private var drawing: LoomBridgeObject?
    private var flags: [UInt8]
    private var updates: [LoomSwipeLayerUpdate] = []
    private var installed: [(CALayer, String)] = []
    private(set) var appliedOffset: CGFloat?
    weak var view: LoomView?
    var timer: CFRunLoopTimer?
    var timerFire: CFTimeInterval = .infinity
    var idlePending: Bool { drawing.map { loom_swipe_waiting($0.id) } ?? false }
    private struct NativePlacement { weak var view: LoomHost?; var x: CGFloat }
    private var nativePlacements: [NativePlacement] = []
    private static let nativeAnimationKey = "loom.reveal.nativePosition"

    init(element: Element, row: CALayer, direction: CGFloat, optionLists: LoomSwipeOptionLists, options: [LoomSwipeOption], images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?, pills: Bool, surface: (CGColor, CGFloat, CGFloat)?, scale: CGFloat, trailingInset: CGFloat, isHeld: Bool) {
        self.row = row
        self.isHeld = isHeld
        self.pills = pills
        let bounds = row.bounds.size
        let mount = loom_swipe_mount(bounds.width, bounds.height, trailingInset, Double(surface?.2 ?? 0), scale, row.masksToBounds, isHeld, row.contents != nil)
        self.mount = mount
        self.scale = mount.scale
        let size = CGSize(width: mount.width, height: bounds.height)
        self.size = size
        let made = LoomSwipeSession.makeButtons(options, direction: direction, size: size, scale: mount.scale, pills: pills, images: images, animatedIcon: animatedIcon)
        buttons = made.0
        flags = made.0.map { $0.animatedIcon == nil ? 0 : 1 }
        super.init(element: element, rowSize: bounds, options: options, layout: made.1, lists: optionLists, direction: direction, time: CACurrentMediaTime())
        container.anchorPoint = .zero
        container.masksToBounds = true
        container.edgeAntialiasingMask = []
        container.actions = LoomSwipeSession.noActions
        container.zPosition = 2
        if let (color, radius, _) = surface {
            let l = CALayer()
            l.actions = LoomSwipeSession.noActions
            l.anchorPoint = .zero
            l.zPosition = mount.surface_z
            if #available(macOS 10.15, *) { l.cornerCurve = .continuous }
            l.backgroundColor = color
            l.cornerRadius = radius
            l.opacity = 0
            l.bounds = CGRect(x: 0, y: 0, width: mount.surface.width, height: mount.surface.height)
            self.surface = l
        }
        for index in layout.drawingOrder { container.addSublayer(buttons[index].slot) }
        configure(animated: false)
    }

    private static func makeButtons(_ options: [LoomSwipeOption], direction: CGFloat, size: CGSize, scale: CGFloat, pills: Bool, images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?) -> ([LoomSwipeButton], LoomSwipeLayout) {
        let titleFont = LoomFont.systemFont(ofSize: 11, weight: .medium)
        let titleLineHeight = ceil(titleFont.ascender - titleFont.descender + titleFont.leading)
        let iconMaxSide = LoomSwipeMetrics.metrics(for: size.height, hasVisualIcons: true, scale: 0.8, titleLineHeight: titleLineHeight).iconMaxSide
        let buttons = options.map { option in
            LoomSwipeButton(option: option, image: option.icon.isEmpty ? nil : images(option.icon),
                            animatedIcon: animatedIcon?(option.id, option.color, iconMaxSide, scale), scale: scale)
        }
        let placed = buttons.map(\.placed)
        let metrics = LoomSwipeMetrics.fitting(height: size.height, buttons: placed, pills: pills, titleLineHeight: titleLineHeight)
        return (buttons, LoomSwipeLayout(metrics: metrics, buttons: placed, direction: direction, size: size, scale: scale))
    }

    func replaceOptions(images: (String) -> CGImage?, animatedIcon: LoomRevealIconFactory?, animated shouldAnimate: Bool) {
        dropAnimations()
        for i in buttons.indices {
            play(i, false)
            buttons[i].slot.removeFromSuperlayer()
        }
        drawing = nil
        appliedOffset = nil
        (buttons, layout) = Self.makeButtons(options, direction: direction, size: size, scale: scale, pills: pills, images: images, animatedIcon: animatedIcon)
        flags = buttons.map { $0.animatedIcon == nil ? 0 : 1 }
        for index in layout.drawingOrder { container.addSublayer(buttons[index].slot) }
        configure(animated: shouldAnimate)
        applyCurrent()
    }

    var offset: CGFloat { layout.header(motion).offset }

    private func visit(_ update: LoomSwipeLayerUpdate, _ body: (CALayer) -> Void) {
        switch update.part {
        case 0: if let row { body(row) }
        case 1: body(container)
        case 2: if let surface { body(surface) }
        case 3: body(buttons[update.index].slot)
        case 4:
            let button = buttons[update.index]
            body(button.background)
            body(button.highlight)
            body(button.iconClip)
        case 5: body(buttons[update.index].icon)
        case 6: body(buttons[update.index].title)
        default: break
        }
    }

    var rowOrigin: CGPoint {
        guard let row = row else { return .zero }
        return CGPoint(x: row.position.x - row.anchorPoint.x * row.bounds.width, y: row.position.y - row.anchorPoint.y * row.bounds.height)
    }

    func attach() {
        guard let row = row, let parent = row.superlayer else { return }
        if containerFollowsRow {
            if container.superlayer !== row { row.addSublayer(container) }
        } else if container.superlayer !== parent {
            parent.insertSublayer(container, above: row)
        }
        if let s = surface {
            if surfaceFollowsRow {
                if s.superlayer !== row { row.insertSublayer(s, at: 0) }
            } else if s.superlayer !== parent {
                parent.insertSublayer(s, below: row)
            }
            let origin: CGPoint = surfaceFollowsRow ? .zero : rowOrigin
            s.position = CGPoint(x: origin.x + surfaceInset, y: origin.y + surfaceInset)
        }
    }

    func detach() {
        for i in buttons.indices { play(i, false) }
        container.removeFromSuperlayer()
        surface?.removeFromSuperlayer()
        placeNativeViews(offset: 0)
        nativePlacements.removeAll()
        if let row = row {
            row.removeAnimation(forKey: "loom.reveal.transform")
            row.transform = CATransform3DIdentity
        }
    }

    func syncNativeViews(_ views: [LoomHost]) -> Bool {
        let changed = nativePlacements.count != views.count || zip(nativePlacements, views).contains { $0.view !== $1 }
        if changed {
            for placement in nativePlacements where !views.contains(where: { $0 === placement.view }) {
                placement.view?.hostLayer?.removeAnimation(forKey: Self.nativeAnimationKey)
            }
        }
        let offset = row?.transform.m41 ?? 0
        nativePlacements = views.map { NativePlacement(view: $0, x: $0.frame.minX - offset) }
        return changed
    }

    private func placeNativeViews(offset: CGFloat, animation: CAKeyframeAnimation? = nil) {
        for placement in nativePlacements {
            guard let view = placement.view, view.isPlaced else { continue }
            view.place(at: CGPoint(x: placement.x + offset, y: view.frame.minY))
            if let animation, let layer = view.hostLayer {
                layer.add(animation, forKey: Self.nativeAnimationKey)
            } else {
                view.hostLayer?.removeAnimation(forKey: Self.nativeAnimationKey)
            }
        }
    }

    private func stage() -> LoomBridgeObject? {
        if drawing == nil {
            let stage = loom_swipe_stage(layout.placed?.id ?? 0)
            drawing = try? LoomBridgeObject(stage)
            updates = Array(repeating: LoomSwipeLayerUpdate(), count: stage.length)
        }
        return drawing
    }

    func render(now: CFTimeInterval) {
        guard let id = stage()?.id else { return }
        run.rest = nil
        let schedule = loom_swipe_render(id, motion.object?.id ?? 0, now, run.idleDelay, flags, flags.count)
        for i in 0..<schedule.icons {
            let change = loom_swipe_icon_change(id, i)
            play(change.button, change.playing)
        }
        if schedule.drag {
            applyCurrent()
            let current = CACurrentMediaTime()
            if timerFire > current, timerFire <= schedule.deadline { return }
            arm(in: max(0, schedule.deadline - current))
        } else if schedule.deferred {
            CFRunLoopPerformBlock(CFRunLoopGetMain(), CFRunLoopMode.commonModes.rawValue) { [weak self] in
                guard let self, self.drawing?.id == id, loom_swipe_current(id, schedule.generation) else { return }
                self.renderNow(now)
            }
            CFRunLoopWakeUp(CFRunLoopGetMain())
        } else {
            renderNow(now)
        }
    }

    private func play(_ index: Int, _ playing: Bool) {
        guard flags[index] == (playing ? 1 : 2) else { return }
        flags[index] = playing ? 2 : 1
        buttons[index].animatedIcon?.setPlaying(playing)
    }

    func settled(_ remaining: Double) {
        guard remaining > 0 else {
            guard let view = view else { return }
            catchUp(to: max(CACurrentMediaTime(), time))
            view.restReveal(self)
            return
        }
        arm(in: remaining)
    }

    func arm(in remaining: Double) {
        timerFire = CACurrentMediaTime() + remaining
        let fire = CFAbsoluteTimeGetCurrent() + remaining
        if let t = timer {
            CFRunLoopTimerSetNextFireDate(t, fire)
            return
        }
        let t = CFRunLoopTimerCreateWithHandler(nil, fire, 1_000_000, 0, 0) { [weak self] _ in self?.timerFired() }
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, .commonModes)
        timer = t
    }

    func timerFired() {
        timer.map { CFRunLoopTimerSetNextFireDate($0, CFAbsoluteTimeGetCurrent() + 1_000_000) }
        timerFire = .infinity
        guard let drawing, let view else { return }
        let wake = loom_swipe_wake(drawing.id, motion.object?.id ?? 0, time, CACurrentMediaTime(), view.isLiveReveal(self))
        if wake.draw {
            renderNow(wake.time)
        } else if wake.rest {
            catchUp(to: wake.time)
            view.restReveal(self)
        } else if wake.time > 0 {
            arm(in: wake.time)
        }
    }

    func invalidateTimer() {
        if let t = timer { CFRunLoopTimerInvalidate(t) }
        timer = nil
        timerFire = .infinity
        drawing = nil
    }

    deinit {
        invalidateTimer()
    }

    func applyCurrent() { draw(at: nil) }

    func dropAnimations() {
        guard !installed.isEmpty else { return }
        LoomLayerTransaction.begin(animated: false)
        for (layer, key) in installed { layer.removeAnimation(forKey: key) }
        installed.removeAll(keepingCapacity: true)
        placeNativeViews(offset: offset)
        LoomLayerTransaction.commit()
        probeLayer = nil
        drawing = nil
    }

    func renderNow(_ now: CFTimeInterval) { draw(at: now) }

    private func draw(at time: CFTimeInterval?) {
        guard let row, let drawing = stage() else { return }
        attach()
        appliedOrigin = rowOrigin
        let now = time ?? 0
        let input = LoomSwipeDraw(now: now, x: appliedOrigin.x, y: appliedOrigin.y, translation: row.transform.m41,
                                  settle: time != nil, surface: surface != nil, strip_follows: containerFollowsRow, surface_follows: surfaceFollowsRow)
        let frame = loom_swipe_draw(drawing.id, motion.object?.id ?? 0, input, flags, flags.count, &updates, updates.count)
        if time != nil {
            guard let rest = try? LoomBridgeObject(frame.rest) else { return }
            run.rest = LoomSwipeRun.Rest(motion: LoomSwipeMotion(rest), time: frame.end)
        }
        let id = drawing.id
        for i in 0..<frame.icons {
            let change = loom_swipe_icon_change(drawing.id, i)
            let delay = change.time - CACurrentMediaTime()
            if delay <= 0 {
                play(change.button, change.playing)
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
                    guard let self, self.drawing?.id == id, loom_swipe_current(id, frame.generation) else { return }
                    self.play(change.button, change.playing)
                }
            }
        }
        var keys = [LoomSwipeKey](repeating: LoomSwipeKey(), count: frame.keys)
        if !keys.isEmpty && !loom_swipe_keys(drawing.id, &keys, frame.keys) { return }
        let start = keys.isEmpty ? 0 : container.convertTime(now, from: nil)
        var native: CAKeyframeAnimation?
        probeLayer = nil
        appliedOffset = frame.offset
        installed.removeAll(keepingCapacity: true)
        LoomLayerTransaction.begin(animated: false)
        for update in updates.prefix(frame.updates) {
            if update.remove != 0 {
                let key = "loom.reveal." + update.target.rawValue
                visit(update) { $0.removeAnimation(forKey: key) }
            } else if update.count == 0 {
                visit(update) { update.set(on: $0) }
            } else {
                let samples = keys[update.start..<(update.start + update.count)]
                let times = samples.map { NSNumber(value: $0.time) }
                let animation = CAKeyframeAnimation(update.keyPath, values: samples.map(update.value), times: times, seconds: frame.duration)
                animation.beginTime = start
                let key = "loom.reveal." + update.target.rawValue
                visit(update) { layer in
                    layer.add(animation, forKey: key)
                    installed.append((layer, key))
                    if probeLayer == nil {
                        probeLayer = layer
                        probeKey = key
                    }
                }
                if update.part == 0, !nativePlacements.isEmpty {
                    native = CAKeyframeAnimation("position.x", values: samples.map { NSNumber(value: $0.relative) }, times: times, seconds: frame.duration)
                    native?.isAdditive = true
                    native?.beginTime = start
                }
            }
        }
        placeNativeViews(offset: frame.offset, animation: native)
        LoomLayerTransaction.commit()
        if time != nil { settled(frame.end == now ? 0 : frame.wake - CACurrentMediaTime()) }
    }

}

extension LoomView {
    func revealElement(at p: CGPoint) -> Element? {
        if let inputPage { return inputPage.target(of: .reveal, at: p) }
        return hit(runtime.root, p, { element in
            guard let options = element.swipeFields, LoomSwipeOptionLists.isOffered(options), revealEdgeClaims(element, options, at: p) else { return false }
            return !LoomSwipeOptionLists.drags(options) || !overflowingStrip(at: p)
        })?.0
    }

    func overflowingStrip(at p: CGPoint) -> Bool {
        deepestElement(at: p) { $0.kind == .hscroll && !$0.style.pager && $0.contentSize.width > $0.frame.width + 1 } != nil
    }

    private func performSwipeDrag(_ action: Int32, _ e: Element, _ arguments: [Value]) {
        runtime.perform(action: action, on: e, arguments: arguments)
    }

    func finishSwipeDrag(translation: CGFloat? = nil, velocity: CGFloat? = nil, cancelled: Bool) {
        guard let s = swipeDrag else { return }
        swipeDrag = nil
        s.finish(translation: translation, velocity: velocity, cancelled: cancelled, at: revealSampleClock(), perform: performSwipeDrag)
    }

    public var isRevealActive: Bool { revealSession != nil }

    public var isRevealOpen: Bool { revealSession?.motion.wantsOpen ?? false }

    public var isTrackingReveal: Bool { revealSession?.tracking == true }

    @discardableResult public func beginReveal(at p: CGPoint, direction: CGFloat) -> Bool {
        guard let e = revealElement(at: p) else { return false }
        return beginReveal(e, direction: direction)
    }

    @discardableResult func beginReveal(_ e: Element, direction: CGFloat) -> Bool {
        if case let .record(options) = e.style.reveal, LoomSwipeOptionLists.drags(options) {
            guard e.swipeFields != nil, LoomSwipeOptionLists.allowsDrag(options, direction: direction, rightToLeft: e.rightToLeft) else { return false }
            if let s = revealSession {
                revealSession = nil; closeOther(s, CACurrentMediaTime())
            }
            if swipeDrag != nil { finishSwipeDrag(cancelled: true) }
            let session = LoomSwipeDragSession(width: rect(of: e).width) { [weak e] in e }
            swipeDrag = session
            session.begin(at: revealSampleClock(), perform: performSwipeDrag)
            return true
        }
        let live = loomRustControls && rustPage?.isLive == true
        if !live { drawForItself(e) }
        let now = CACurrentMediaTime(), row = live ? rustPage?.heldLayer(of: e, starts: true) : e.renderObject as? CALayer
        defer { if live, !isShowingReveal(of: e) { rustPage?.releaseRow(e) } }
        if let s = revealSession, s.element !== e || s.row !== row {
            revealSession = nil; closeOther(s, now)
        }
        if revealSession == nil, let i = closingReveals.firstIndex(where: { $0.element === e && $0.row === row }) {
            revealSession = closingReveals.remove(at: i)
        }
        if let s = revealSession {
            switch s.resume(toward: direction, at: now) {
            case .refused: return false
            case .ended: finishReveal(s)
            case .continues: break
            }
        }
        if revealSession == nil {
            guard let row, row.superlayer != nil, let rec = e.swipeFields else { return false }
            let lists = LoomSwipeOptionLists(rec)
            let theme = self.theme
            let options = lists.options(direction: direction, rightToLeft: e.rightToLeft, theme: theme)
            guard !options.isEmpty else { return false }
            let surface = rec["surface"].flatMap { ColorRef($0) }.flatMap { theme.colorOrNil($0) }.map { ($0, CGFloat(rec["surfaceRadius"]?.asFiniteDouble ?? 14), CGFloat(rec["surfaceInset"]?.asFiniteDouble ?? 3)) }
            let session = LoomSwipeSession(element: e, row: row, direction: direction, optionLists: lists, options: options, images: { theme.images?($0) }, animatedIcon: makeRevealIcon, pills: rec["style"]?.asString == "pills", surface: surface, scale: window?.loomRasterScale ?? 2, trailingInset: CGFloat(rec["trailingInset"]?.asFiniteDouble ?? 0), isHeld: live)
            _ = session.syncNativeViews(revealNativeViews(in: e))
            revealSession = session
        }
        guard let s = revealSession else { return false }
        s.completion = nil; s.begin(); updateReveal(translation: 0)
        return true
    }

    public func updateReveal(translation: CGFloat, velocity: CGFloat? = nil) {
        if let d = swipeDrag { d.move(translation, velocity: velocity, at: revealSampleClock(), perform: performSwipeDrag); return }
        guard let s = revealSession, s.motion.state == .dragging else { return }
        let now = CACurrentMediaTime()
        let turned = s.run.drag(to: translation, velocity: velocity, sampledAt: revealSampleClock(), now: now, reduceMotion: LoomMotionPreferences.reduceMotion)
        if turned { LoomSystemHapticPerformer().perform(.alignment, timing: .now) }
        settleReveal(s, now)
    }

    public func endReveal(translation: CGFloat, velocity: CGFloat? = nil, cancelled: Bool = false) {
        if swipeDrag != nil {
            finishSwipeDrag(translation: translation, velocity: velocity, cancelled: cancelled)
            return
        }
        guard let s = revealSession, s.motion.state == .dragging else { return }
        let now = CACurrentMediaTime()
        s.tracking = false
        let commit = s.run.lift(at: translation, velocity: velocity, sampledAt: revealSampleClock(), now: now, cancelled: cancelled, animated: !LoomMotionPreferences.reduceMotion)
        if commit, let option = s.primary, deliverReveal(s, option) { return }
        settleReveal(s, now)
    }

    func closeOther(_ s: LoomSwipeSession, _ now: CFTimeInterval) {
        closingReveals.append(s)
        guard s.motion.state != .filling else { return }
        s.close(at: now, animated: !LoomMotionPreferences.reduceMotion)
        settleReveal(s, now)
    }

    func isLiveReveal(_ s: LoomSwipeSession) -> Bool {
        revealSession === s || closingReveals.contains { $0 === s }
    }

    func finishAllReveals() {
        revealWheel.reset(); revealWheelCandidate = nil; finishSwipeDrag(cancelled: true)
        if let s = revealSession { finishReveal(s) }
        for s in closingReveals { finishReveal(s) }
    }

    public func closeReveal(animated: Bool = true) {
        if swipeDrag != nil { finishSwipeDrag(cancelled: true) }
        guard let s = revealSession, s.motion.state != .filling else { return }
        let now = CACurrentMediaTime()
        s.close(at: now, animated: animated && !LoomMotionPreferences.reduceMotion)
        settleReveal(s, now)
    }

    public func fillReveal() {
        guard let s = revealSession else { return }
        let now = CACurrentMediaTime()
        s.tracking = false
        s.completion = { [weak self, weak s] in
            DispatchQueue.main.asyncAfter(deadline: .now() + LoomSwipeRun.fillHold) {
                guard let self = self, let s = s, self.isLiveReveal(s), s.motion.state == .filling else { return }
                let now = CACurrentMediaTime()
                s.close(at: now, animated: !LoomMotionPreferences.reduceMotion)
                self.settleReveal(s, now)
            }
        }
        s.run.fill(s.size.width, at: now, animated: !LoomMotionPreferences.reduceMotion)
        settleReveal(s, now)
    }

    func settleReveal(_ s: LoomSwipeSession, _ now: CFTimeInterval) {
        s.view = self
        s.render(now: now)
    }

    func restReveal(_ s: LoomSwipeSession) {
        if s.motion.state == .closed {
            finishReveal(s)
            return
        }
        if s.motion.isAtRest {
            s.dropAnimations()
            if let c = s.completion {
                s.completion = nil
                c()
            }
        } else {
            settleReveal(s, s.time)
        }
    }

    func finishReveal(_ s: LoomSwipeSession) {
        LoomLayerTransaction.begin(animated: false)
        s.detach()
        LoomLayerTransaction.commit()
        s.invalidateTimer()
        if revealSession === s { revealSession = nil }
        closingReveals.removeAll { $0 === s }
        if s.isHeld, !isShowingReveal(of: s.element) { rustPage?.releaseRow(s.element) }
    }

    private func isShowingReveal(of row: Element?) -> Bool { revealSession?.element === row || closingReveals.contains { $0.element === row } }

    @discardableResult private func deliverReveal(_ s: LoomSwipeSession, _ option: LoomSwipeOption) -> Bool {
        guard let e = s.element, let delivery = s.deliver(option, busy: isBusy(e)) else { return false }
        defer { s.finishDelivery() }
        switch delivery {
        case .fill: fillReveal()
        case .update:
            settleReveal(s, CACurrentMediaTime())
            DispatchQueue.main.asyncAfter(deadline: .now() + LoomSwipeRun.updateTimeout) { [weak self, weak s] in
                guard let self, let s, s.closeAfterUpdate(active: self.revealSession === s) else { return }
                self.closeReveal()
            }
        case .close: closeReveal(animated: true)
        }
        if let a = e.style.onReveal { runtime.perform(action: a, on: e, arguments: [.string(option.id)]) }
        return true
    }

    private func revealButton(_ s: LoomSwipeSession, _ p: CGPoint) -> Int? {
        guard s.container.superlayer != nil else { return nil }
        let presentation = s.motion.isAtRest ? nil : s.container.presentation()
        let drawingLayer = presentation ?? s.container
        let coordinateSpace = presentation == nil ? content : content.presentation() ?? content
        let local = drawingLayer.convert(p, from: coordinateSpace)
        guard drawingLayer.bounds.contains(local) else { return nil }
        return s.layout.button(at: local) {
            let slot = s.buttons[$0].slot
            let shown = presentation == nil ? slot : slot.presentation() ?? slot
            return (shown.frame, CGFloat(shown.opacity), shown.sublayerTransform.m11)
        }
    }

    private func highlightReveal(_ b: LoomSwipeButton, _ on: Bool) {
        guard b.highlighted != on else { return }
        b.highlighted = on
        let from = b.highlight.presentation()?.opacity ?? b.highlight.opacity
        LoomLayerTransaction.begin(animated: false)
        b.highlight.removeAnimation(forKey: "opacity")
        b.highlight.opacity = on ? 1 : 0
        if !LoomMotionPreferences.reduceMotion {
            let a = CABasicAnimation("opacity", from: from, to: on ? 1 : 0, seconds: on ? 0.08 : 0.18, curve: .init(name: .easeOut))
            b.highlight.add(a, forKey: "opacity")
        }
        LoomLayerTransaction.commit()
    }

    public func handleRevealScrollWheel(_ event: LoomInputEvent, at point: CGPoint?) -> Bool { revealScrollWheel(event, phase: event.eventPhase, momentum: event.eventMomentum, at: point) }

    func revealScrollDelta(_ event: LoomInputEvent) -> CGPoint { CGPoint(x: event.scrollingDeltaX, y: event.scrollingDeltaY) }

    func heldRevealScroll(_ event: LoomInputEvent, at point: CGPoint) -> LoomSwipeHeldEvent { LoomSwipeHeldEvent(event: event, point: point) }

    func replayRevealScroll(_ held: LoomSwipeHeldEvent) { if let event = held.event.appKitEvent { scrollWheelAfterReveal(event, at: held.point) } }
    func claimRevealScroll(_ event: LoomInputEvent) { if let event = event.appKitEvent { onClaimedRevealScroll?(event) } }

    func syncReveal() {
        if let s = revealSession { syncReveal(s) }
        for s in closingReveals { syncReveal(s) }
    }

    func syncReveal(_ s: LoomSwipeSession) {
        guard let e = s.element, let row = s.row, row.superlayer != nil,
              (s.isHeld ? rustPage?.heldLayer(of: e) : e.renderObject as? CALayer) === row else { finishReveal(s); return }
        let nativesChanged = s.syncNativeViews(revealNativeViews(in: e))
        guard row.bounds.size == s.rowSize else { finishReveal(s); return }
        guard let record = e.swipeFields else { finishReveal(s); return }
        switch s.update(lists: LoomSwipeOptionLists(record), at: CACurrentMediaTime(), rightToLeft: e.rightToLeft, active: revealSession === s, convert: { LoomSwipeOption($0, theme: theme) }) {
        case .ended: return finishReveal(s)
        case .close: return closeReveal()
        case let .replace(close):
            s.replaceOptions(images: { theme.images?($0) }, animatedIcon: makeRevealIcon, animated: !LoomMotionPreferences.reduceMotion)
            if close { closeReveal() } else { settleReveal(s, s.time) }
            return
        case .keep: break
        }
        let offsetChanged = s.appliedOffset.map { $0 != row.transform.m41 } ?? false
        let expectedParent = s.containerFollowsRow ? row : row.superlayer
        let expectedSurfaceParent = s.surfaceFollowsRow ? row : row.superlayer
        let surfaceMoved = s.surface.map { $0.superlayer !== expectedSurfaceParent } ?? false
        guard nativesChanged || offsetChanged || !s.surfaceFollowsRow && s.rowOrigin != s.appliedOrigin || s.container.superlayer !== expectedParent || surfaceMoved || s.rest != nil && !s.motion.isAtRest && (s.probeLayer.map { $0.animation(forKey: s.probeKey) == nil } ?? false) else { return }
        let now = CACurrentMediaTime()
        s.catchUp(to: now)
        settleReveal(s, now)
    }

    private func revealNativeViews(in element: Element) -> [LoomHost] {
        var views: [LoomHost] = []
        func collect(_ element: Element) {
            if let view = nativeControl(for: element)?.view ?? textField(for: element), view.superview != nil {
                view.wantsLayer = true
                views.append(view)
            }
            for child in element.children { collect(child) }
        }
        if let page = rustPage, page.isLive { page.visitMedia(in: page.mediaTarget(element), collect) } else { collect(element) }
        return views
    }
}

extension LoomView: LoomSwipeWheelHost, LoomSwipePressHost {
    var isRevealScrollInverted: Bool { revealScrollInverted?() ?? LoomView.isScrollInverted }

    var revealedElement: Element? { revealSession?.element }

    func revealScrollStarted() { pendingReveal = nil; layerScroll?.yieldTouch() }

    var revealPressed: Int? {
        get { revealSession?.pressed }
        set { revealSession?.pressed = newValue }
    }

    var revealButtonCount: Int { revealSession?.buttons.count ?? 0 }

    var revealOptionCount: Int { revealSession?.options.count ?? 0 }

    func revealButton(at point: CGPoint) -> Int? { revealSession.flatMap { revealButton($0, point) } }

    func revealRowContains(_ point: CGPoint) -> Bool {
        guard let s = revealSession, s.isHeld else { return revealSession?.element.map { drawnContains($0, point) } ?? false }
        return s.row?.superlayer.map { CGRect(origin: s.rowOrigin, size: s.rowSize).contains($0.convert(point, from: content)) } ?? false
    }

    func highlightReveal(_ button: Int, _ on: Bool) {
        guard let s = revealSession else { return }
        highlightReveal(s.buttons[button], on)
    }

    func deliverReveal(_ option: Int) {
        guard let s = revealSession else { return }
        deliverReveal(s, s.options[option])
    }
}
