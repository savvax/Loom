#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomLayoutPlans
import LoomNavigation

final class LoomModalBubble: LoomDocumentModalMorphing, LoomHostMotionPlayer {
    private let request: LoomDocumentModal.MorphRequest
    private let player: LoomBridgeObject
    private let content: LoomHostView
    private weak var realView: LoomHostView?
    private let hostDim: LoomColor?
    private let bubble = LoomNativeContainerView(nil, takesHits: true)
    private let lens = LoomHostView(frame: .zero)
    private let picture = SimpleLayer()
    private let shadow: LoomView
    private let border: LoomView?
    private let ink: Value
    private let landingPlace: CGPoint?
    private var opens: Bool
    private var shown = CGRect.zero

    init?(_ request: LoomDocumentModal.MorphRequest, realView: LoomHostView? = nil, reducesMotion: Bool = LoomDocumentModal.host.reduceMotion()) {
        let host = request.host, live = request.liveControl
        let style = ModalMorphStyle(cornerRadius: request.cornerRadius, controlCornerRadius: request.controlCornerRadius, controlCorners: request.controlCorners.rawValue,
                                    borderWidth: request.borderWidth, backgroundAlpha: request.background?.alpha, hasControl: request.image != nil)
        let size = request.liveContent.frame.size
        let viewport = live.map { host.convert($0.host.viewport ?? $0.host.bounds, from: $0.host) }
        let answer = loom_modal_player(style, .init(request.control), .init(request.modal), request.opening, .init(request.startingFrame ?? .zero),
            request.startingFrame != nil, .init(width: size.width, height: size.height), .init(viewport ?? .zero), live != nil, reducesMotion)
        guard let player = try? LoomBridgeObject(answer) else { return nil }
        (self.request, self.player, content, self.realView, landingPlace) = (request, player, request.liveContent, realView, live?.layer.position)
        opens = request.opening
        hostDim = live != nil && host.backgroundColor.alpha > 0 ? host.backgroundColor : nil
        shadow = Self.box(over: host)
        border = request.borderWidth > 0 ? Self.box(over: host) : nil
        ink = .string(request.borderColor?.srgbComponents.map {
            loomFormatRGBAHex(red: $0.x, green: $0.y, blue: $0.z, alpha: $0.w, uppercase: false)
        } ?? "clear")
        lens.isEventLess = true
        (picture.contents, picture.cornerRadius, picture.maskedCorners, picture.masksToBounds) = (request.image, request.controlCornerRadius, request.controlCorners, true)
        for view in views { host.addSubview(view) }
        bubble.addSubview(lens)
        bubble.addSubview(LoomLayerView(picture))
        lens.takeSubview(content)
        content.frame = CGRect(origin: .zero, size: content.frame.size)
        live?.layer.isHidden = false
        realView?.isHidden = true
        show(player.use { loom_modal_advance($0, 0, false, NavigationLayout.shadowOpacity) }.frame)
        LoomHostMotion.play(self)
    }

    private var views: [LoomHostView] { [shadow, bubble] + (border.map { [$0] } ?? []) }
    var movesIn: LoomHostWindow? { request.host.window }
    var isOpening: Bool { presentedOpeningFrame != nil }
    var presentedOpeningFrame: CGRect? { opens && shown.width > 0 ? shown : nil }

    func advance(to time: TimeInterval) -> Bool {
        let tick = player.use { loom_modal_advance($0, time, true, NavigationLayout.shadowOpacity) }
        guard tick.frame.valid else { return false }
        show(tick.frame)
        guard tick.completed else { return true }
        opens = false
        finish(tick.finish)
        request.completion()
        return false
    }

    func cancel() {
        LoomHostMotion.stop(self)
        opens = false
        finish(player.use(loom_modal_cancel))
    }

    func retarget(to modal: CGRect, contentSize: CGSize) {
        let frame = player.use {
            loom_modal_redirect($0, .init(modal), .init(width: contentSize.width, height: contentSize.height), LoomHostMotion.now(), NavigationLayout.shadowOpacity)
        }
        guard frame.valid else { return }
        show(frame)
        content.frame = CGRect(origin: .zero, size: contentSize)
    }

    private static func box(over host: LoomHostView) -> LoomView {
        let view = LoomView(document: LoomPlans.morph, frame: host.bounds, trust: .app)
        (view.backgroundToken, view.autoresizingMask, view.acceptsFocus, view.userInteractionEnabled) = ("clear", [.width, .height], false, false)
        return view
    }

    private func show(_ frame: ModalMorphFrame) {
        shown = frame.rect
        bubble.frame = frame.rect
        bubble.cornerRadius = frame.radius
        let corners = [frame.radii.bottomLeft, frame.radii.bottomRight, frame.radii.topLeft, frame.radii.topRight]
        bubble.maskedCorners = (corners.min() ?? 0) * 2 < CGFloat(frame.radius) ? request.controlCorners : .all
        bubble.backgroundColor = request.background.flatMap { $0.copy(alpha: $0.alpha * CGFloat(frame.backgroundOpacity)) } ?? .clear
        let size = CGSize(width: frame.content.width, height: frame.content.height), scale = CGSize(width: frame.contentScale, height: frame.contentScale)
        lens.frame = CGRect(x: frame.contentPosition.x - size.width / 2, y: frame.contentPosition.y - size.height / 2, width: size.width, height: size.height)
        lens.pose = { LoomHostViewPose(opacity: nil, offset: .zero, scale: scale) }
        lens.alphaValue = frame.contentOpacity
        (picture.bounds, picture.position, picture.opacity) = (frame.controlBounds, frame.controlPosition, Float(frame.controlOpacity))
        draw(frame, corners, in: shadow, shadow: frame.shadowOpacity, line: 0)
        if let border { draw(frame, corners, in: border, shadow: 0, line: frame.borderWidth) }
        if let layer = request.liveControl?.layer, let landingPlace, let offset = frame.landingOffset {
            layer.position = CGPoint(x: landingPlace.x + offset.x, y: landingPlace.y + offset.y)
        }
        if let hostDim { request.host.backgroundColor = hostDim.copy(alpha: hostDim.alpha * CGFloat(frame.dimOpacity)) ?? .clear }
    }

    private func draw(_ frame: ModalMorphFrame, _ corners: [CGFloat], in box: LoomView, shadow: CGFloat, line: CGFloat) {
        box.runtime.set("look", .record([
            "rect": LoomDocumentModal.rectValue(frame.rect), "corners": .list(corners.map { .double($0) }), "ink": ink,
            "line": .double(line), "blur": .double(NavigationLayout.shadowRadius), "shadow": .double(shadow),
        ]))
        box.updateNow()
    }

    private func finish(_ ending: LoomModalEnding) {
        guard ending.restore else { return }
        if let landingPlace { request.liveControl?.layer.position = landingPlace }
        if ending.show { realView?.isHidden = false }
        request.restore(content)
        if ending.remove { views.forEach { $0.removeFromSuperview() } }
    }
}
#endif
