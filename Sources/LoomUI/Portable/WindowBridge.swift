import Foundation
import LoomCore
import LoomNavigation

public protocol LoomEventTransparentView: AnyObject {
    var isEventLess: Bool { get }
}

public struct LoomWindowBridge {
    public static let routed = LoomWindowBridge()

    private func routed(_ window: LoomPlatformWindow) -> LoomRoutedWindow? { window as? LoomRoutedWindow }

    public func inLiveSwiping(_ window: LoomPlatformWindow) -> Bool { routed(window)?.router.isSwiping == true }
    public func navigationSwipeBlocked(_ window: LoomPlatformWindow) -> Bool { routed(window)?.router.isSwipeBlocked == true }
    public func blocksNavigationSwipe(_ window: LoomPlatformWindow) -> Bool { routed(window)?.blocksSwipe?(window) == true }
    public func abortSwiping(_ window: LoomPlatformWindow) { routed(window)?.router.abortSwipe() }
    public func acceptsFirstMouse(_ window: LoomPlatformWindow) -> Bool { routed(window)?.acceptFirstMouse ?? true }
    public func removeAllHandlers(_ window: LoomPlatformWindow, _ owner: AnyObject) { routed(window)?.router.removeAll(of: owner) }
    public func removeObserver(_ window: LoomPlatformWindow, _ owner: AnyObject) { routed(window)?.router.removeResponder(of: owner) }
    func keepingFront(_ window: LoomPlatformWindow?, _ register: () -> Void) {
        if let router = window.flatMap(routed)?.router { router.keepingFront(register) } else { register() }
    }
    public func removeKeyHandler(_ window: LoomPlatformWindow, _ owner: AnyObject, _ code: UInt16) { routed(window)?.router.removeKey(code, of: owner) }
    public func applyResponderIfNeeded(_ window: LoomPlatformWindow) { routed(window)?.applyResponder() }
    public func ensureSwipeBlocker(_ window: LoomPlatformWindow, _ blocks: @escaping (LoomPlatformWindow) -> Bool) {
        if let window = routed(window), window.blocksSwipe == nil { window.blocksSwipe = blocks }
    }
    public func setScrollWheelHandler(_ window: LoomPlatformWindow, _ owner: AnyObject, _ action: @escaping (LoomPlatformEvent) -> Bool) {
        routed(window)?.router.setPointer(.scroll, with: owner, priority: .gesture) { ($0 as? LoomPlatformEvent).map(action) == true ? .invoked : .rejected }
    }
    public func trackSwipe(_ window: LoomPlatformWindow, _ view: LoomPlatformView, _ update: @escaping (LoomPlatformEvent?) -> Void) {
        routed(window)?.router.track(view) { update($0 as? LoomPlatformEvent) }
    }
    public func setKeyHandler(_ window: LoomPlatformWindow, _ owner: AnyObject, _ code: UInt16, _ priority: HandlerPriority, _ modifiers: LoomPlatformModifiers?, _ action: @escaping (LoomPlatformEvent) -> KeyHandlerResult) {
        routed(window)?.router.setKey(code, with: owner, priority: priority, modifiers: modifiers.map { LoomModifierFlags(rawValue: UInt($0.rawValue)) }) { ($0 as? LoomPlatformEvent).map(action) ?? .rejected }
    }
    public func setResponder(_ window: LoomPlatformWindow, _ owner: AnyObject, _ priority: HandlerPriority, _ target: @escaping () -> LoomPlatformResponder?) {
        routed(window)?.router.setResponder(with: owner, priority: priority, ignoring: LoomWindowRouter.movementKeys, target)
        #if LOOM_PORTABLE
        if let page = owner as? LoomController, page.isLoaded() { window.keepField(for: page, in: page.view) }
        #endif
    }
}

public extension LoomView {
    static var defaultBackgroundColor: () -> LoomColor {
        get { LoomAppearance.backgroundColor }
        set { LoomAppearance.backgroundColor = newValue }
    }
    static var defaultListBackgroundColor: () -> LoomColor {
        get { LoomAppearance.listBackgroundColor }
        set { LoomAppearance.listBackgroundColor = newValue }
    }
    static var windowBridge = LoomWindowBridge.routed
}

extension LoomPlatformWindow {
    var isCoveredBySheetOrMenu: Bool { hasOwnSheetOrMenu || LoomMenuPresenter.isShown }
}

public extension LoomPlatformView {
    func _mouseInside() -> Bool {
        guard let window else { return false }
        let point = window.mouseLocationOutsideOfEventStream
        guard let hit = window.contentView?.hitTest(point) else { return false }
        let transparent = (hit as? LoomEventTransparentView)?.isEventLess == true
        return (transparent || hit === self || hit.isDescendant(of: self)) && bounds.contains(convert(point, from: nil))
    }

    func onHorizontalSwipe(in window: LoomPlatformWindow?, _ handler: @escaping (inout LoomSwipeTracker, Bool) -> Bool) {
        guard let window else { return }
        let bridge = LoomView.windowBridge
        bridge.ensureSwipeBlocker(window) { $0.isCoveredBySheetOrMenu }
        bridge.setScrollWheelHandler(window, self) { [weak self, weak window] event in
            guard event.eventPhase == .began, let self, let window, !bridge.inLiveSwiping(window),
                  !(self is LoomNavigationStage && bridge.navigationSwipeBlocked(window)),
                  var tracker = LoomSwipeTracker(event, inverted: LoomSwipeInput.isInverted), self._mouseInside(),
                  handler(&tracker, true) else { return false }
            let router = (window as? LoomRoutedWindow)?.router
            router?.resumeSwipe = { [weak self] distance, speed, time in
                guard self != nil else { return }
                tracker.resume(distance, velocity: speed, time: time)
                _ = handler(&tracker, true)
            }
            bridge.trackSwipe(window, self) { [weak self, weak router] event in
                guard let self else { return }
                if let event, event.eventKind == .scroll, event.eventPhase == .changed, !self._mouseInside() { return }
                let flings = (self as? LoomNavigationStage)?.swipeBackUsesDistanceThreshold == false
                guard var next = tracker.advanced(by: event, inverted: LoomSwipeInput.isInverted, width: self.bounds.width, flings: flings) else { return }
                router?.swipeSpeed = next.velocity
                _ = handler(&next, event != nil)
                tracker = next
            }
            return false
        }
    }
}
