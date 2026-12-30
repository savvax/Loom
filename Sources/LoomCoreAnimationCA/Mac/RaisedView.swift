import AppKit
import LoomCore

package protocol LoomRaisedOwner: LoomHost {
    func takesRaisedPress(at point: CGPoint, in content: CALayer) -> Bool
}

package final class LoomRaisedView: NSView {
    package let plane: LoomRaisedPlane
    package weak var owner: LoomRaisedOwner?
    package let content = CALayer()

    package init(frame frameRect: NSRect, plane: LoomRaisedPlane = .above) {
        self.plane = plane
        super.init(frame: frameRect)
        wantsLayer = true
        layerContentsRedrawPolicy = .never
        layer?.masksToBounds = true
        if plane.fillsHost {
            autoresizingMask = [.width, .height]
            layer?.zPosition = LoomRaisedPlane.belowZ
        }
        content.anchorPoint = .zero
        content.actions = ["bounds": NSNull(), "position": NSNull(), "sublayers": NSNull()]
        layer?.addSublayer(content)
    }

    required init?(coder: NSCoder) { fatalError() }

    package override var isFlipped: Bool { true }
    package override var wantsUpdateLayer: Bool { true }
    package override func updateLayer() {}
    package override func isAccessibilityElement() -> Bool { false }
    package override func accessibilityChildren() -> [Any]? { plane.answers ? super.accessibilityChildren() : nil }
    package override func menu(for event: NSEvent) -> NSMenu? { plane.answers ? super.menu(for: event) : nil }

    package override func hitTest(_ point: NSPoint) -> NSView? {
        guard plane.takesPress(isHidden: isHidden, isOwned: owner != nil), let owner else { return nil }
        if let v = super.hitTest(point), v !== self { return v }
        return owner.takesRaisedPress(at: convert(point, from: superview), in: content) ? owner.appKitView : nil
    }

    package func fit(_ bounds: CGRect) {
        if frame != bounds { frame = bounds }
        let inner = CGRect(origin: .zero, size: bounds.size)
        if content.frame != inner {
            LoomLayerTransaction.begin(animated: false)
            content.frame = inner
            LoomLayerTransaction.commit()
        }
    }
}

package protocol LoomGlideHosted: NSView {
    func show(_ fresh: [CGRect], glidingIn document: LoomMediaDocumentView)
}

public final class LoomMediaDocumentView: NSView, LoomMediaStackHost {
    public override var isFlipped: Bool { true }
    public override func hitTest(_ point: NSPoint) -> NSView? {
        let view = super.hitTest(point)
        return view === self ? nil : view
    }
    public override func isAccessibilityElement() -> Bool { false }

    package weak var overlay: NSView?
    private let stack = LoomMediaScrollStack()

    package var stackedItems: [NSView] { subviews }
    package var overlayItem: NSView? { overlay }
    package func holds(_ view: NSView) -> Bool { view.superview === self }
    package func isRaised(_ view: NSView) -> Bool { view is LoomRaisedView }
    package func isAbove(_ view: NSView) -> Bool { (view as? LoomRaisedView)?.plane == .above }

    package func place(_ view: NSView, below ceiling: NSView?) {
        addSubview(view, positioned: ceiling == nil ? .above : .below, relativeTo: ceiling)
    }

    package func addMedia(_ view: NSView) {
        autoreleasepool { stack.add(media: view, to: self) }
    }

    package func follow(_ content: CALayer) {
        guard let followed = LoomMediaScrollContainerPolicy.follow(contentOrigin: content.position, contentSize: content.bounds.size, currentFrame: frame) else { return }
        frame = followed
    }

    package private(set) var glideRect: CGRect?

    package func cover(_ rows: ClosedRange<CGFloat>?) {
        guard let rows, let superview else {
            glideRect = nil
            return
        }
        let shown = glideRect ?? convert(superview.bounds, from: superview), covered = shown.minY...shown.maxY
        guard let next = LoomMediaScrollContainerPolicy.glideCover(covered, reaching: rows, in: bounds.height) else { return }
        func rect(_ rows: ClosedRange<CGFloat>) -> CGRect {
            CGRect(x: 0, y: rows.lowerBound, width: bounds.width, height: rows.upperBound - rows.lowerBound)
        }
        glideRect = rect(next)
        show(LoomMediaScrollContainerPolicy.newRows(next, besides: covered).map(rect), in: self)
    }

    private func show(_ fresh: [CGRect], in view: NSView) {
        for hosted in view.subviews {
            (hosted as? LoomGlideHosted)?.show(fresh, glidingIn: self)
            show(fresh, in: hosted)
        }
    }

    public override func didAddSubview(_ subview: NSView) {
        super.didAddSubview(subview)
        stack.added(subview, to: self)
    }
}

package final class LoomMediaScrollContainer: NSView {
    package typealias Document = LoomMediaDocumentView

    package let document = Document()
    package var followedOpacity: Float?

    package override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.masksToBounds = true
        document.wantsLayer = true
        document.clipsToBounds = false
        document.layer?.masksToBounds = false
        addSubview(document)
    }

    required init?(coder: NSCoder) { fatalError() }

    package override var isFlipped: Bool { true }
    package override func hitTest(_ point: NSPoint) -> NSView? {
        let view = super.hitTest(point)
        return view === self ? nil : view
    }
    package override func isAccessibilityElement() -> Bool { false }

    private var visibleMask: CALayer?

    package func place(frame: CGRect, content: CALayer) {
        if LoomMediaScrollMaskPlan.shouldUpdateFrame(current: self.frame, next: frame) { self.frame = frame }
        document.follow(content)
    }

    package func clip(to geometry: LoomMediaScrollGeometry) {
        guard let layer else { return }
        let visible = geometry.visibleClipMask(in: layer.bounds)
        guard LoomMediaScrollMaskPlan.shouldKeepMask(visibleRect: visible), let visible else {
            if layer.mask != nil { layer.mask = nil }
            visibleMask = nil
            return
        }
        let mask = visibleMask ?? CALayer()
        visibleMask = mask
        LoomLayerTransaction.begin(animated: false)
        mask.backgroundColor = CGColor(gray: 0, alpha: 1)
        mask.frame = visible
        if layer.mask !== mask { layer.mask = mask }
        LoomLayerTransaction.commit()
    }
}

package extension NSView {
    func restack(_ view: NSView, below ceiling: NSView?) {
        let views = subviews
        guard let index = views.firstIndex(of: view) else { return }
        let limit = ceiling.flatMap { views.firstIndex(of: $0) }
        guard ceiling == nil || limit != nil, let move = LoomScrollPlane.move(from: index, below: limit, count: views.count) else { return }
        switch move {
        case let .below(neighbour): addSubview(view, positioned: .below, relativeTo: views[neighbour])
        case .top: addSubview(view, positioned: .above, relativeTo: nil)
        }
    }
}
