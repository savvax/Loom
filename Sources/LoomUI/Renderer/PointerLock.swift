import CLoomHost
import Foundation
import LoomCore

public struct PointerCapture {
    public static let system = PointerCapture(lock: loom_pointer_lock, isLocked: loom_pointer_locked, move: {
        let move = loom_pointer_move()
        return CGSize(width: Double(move.dx), height: Double(move.dy))
    }, unlock: loom_pointer_unlock)

    var lock: () -> Bool
    var isLocked: () -> Bool
    var move: () -> CGSize
    var unlock: () -> Void
}

public final class PointerLock {
    static var capture = RenderWindows.current.pointer
    static var hint: String? = "Press Esc to exit"
    public private(set) static var current: PointerLock?

    public static var active: PointerLock? {
        guard let look = current, look.window === RenderWindows.current else { return nil }
        if look.isValid { return look }
        look.release()
        return nil
    }

    private let window = RenderWindows.current
    private weak var screen: Screen?
    private weak var root: Screen?
    private weak var element: Element?
    private let place: CGPoint
    private let startedAt: Double
    private var scale: Double
    private var spot: CGPoint?
    private var awaitsRelease = true
    private var travel = LoomPointerLockPolicy.Travel()

    private init(_ element: Element, on screen: Screen, at place: CGPoint, time: Double) {
        (self.element, self.screen, self.place, startedAt) = (element, screen, place, time)
        scale = Double(screen.painter.scale)
        root = Array(sequence(first: screen, next: \.parent)).last
    }

    static func begin(_ element: Element, on screen: Screen, at place: CGPoint, time: Double) -> Bool {
        guard capture.lock() else { return false }
        let look = PointerLock(element, on: screen, at: place, time: time)
        current = look
        look.report(locked: true)
        return true
    }

    private var target: (Screen, Element)? {
        guard let screen, let element, element.style.onLook != nil, screen.shows(element) else { return nil }
        return (screen, element)
    }

    private var isValid: Bool {
        guard Self.capture.isLocked(), let root, RenderWindows.current.screen === root, !root.showsMenu, !root.editing, let element = target?.1 else { return false }
        return !element.style.disabled
    }

    private func report(locked: Bool) {
        guard let (screen, element) = target else { return }
        screen.look(element, travel.take().arguments(locked: locked, scale: scale))
    }

    private func collect() -> Bool {
        let move = Self.capture.move()
        travel.add(move.width, move.height)
        return Self.capture.isLocked()
    }

    func release() {
        guard Self.current === self else { return }
        Self.current = nil
        if Self.capture.isLocked() { _ = collect() }
        Self.capture.unlock()
        report(locked: false)
        loom_host_redraw()
    }

    public static func frame(scale: Double) {
        guard let look = active else { return }
        look.scale = scale
        guard look.collect() else { return look.release() }
        if !look.travel.isEmpty { look.report(locked: true) }
    }

    public func route(_ kind: UInt32, _ p: CGPoint, button: UInt32) -> CGPoint? {
        switch kind {
        case 0:
            if !collect() || !travel.isEmpty { loom_host_redraw() }
            return nil
        case 1:
            if LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: button == 1 ? .secondaryDown : .primaryDown, keyCode: 0, hasCommand: false, hasControl: false, sameWindow: true) { release() }
            return spot
        case 2:
            guard awaitsRelease else { return spot }
            (awaitsRelease, spot) = (false, spot ?? p)
            return nil
        default: return nil
        }
    }

    public static func end(in window: LoomRenderWindow) {
        guard let current, current.window === window else { return }
        current.release()
    }

    public static func end() { current?.release() }

    public static func end(on screen: Screen) {
        guard let current, current.screen === screen else { return }
        current.release()
    }

    public func start(at p: CGPoint) { spot = spot ?? p }

    public func scroll(dx: Double, dy: Double, precise: Bool) { screen?.scrollAction(at: place, dx: dx, dy: dy, precise: precise) }

    public func pinch(by magnification: Double, _ phase: Screen.Pinch) { screen?.pinch(place, by: magnification, phase) }
    public func twist(by degrees: Double, _ phase: Screen.Pinch) { screen?.twist(place, by: degrees, phase) }

    public static func takesKey(_ name: String, modifiers: UInt32) -> Bool {
        guard let look = active else { return false }
        let key = name == "escape" ? LoomPointerLockPolicy.escapeKeyCode : 0
        guard LoomPointerLockPolicy.shouldReleaseOnMonitor(kind: .keyDown, keyCode: key, hasCommand: modifiers & 8 != 0, hasControl: false, sameWindow: true) else { return false }
        let root = look.root
        look.release()
        guard name == "escape" else { return false }
        if RenderWindows.current.stage?.offersKey(name, modifiers: modifiers) != true { _ = root?.takes(name, modifiers: modifiers) }
        return true
    }

    static func holds(_ screen: Screen) -> Bool { current?.screen === screen }

    static func shownHint(on screen: Screen, at time: Double) -> (text: String, elapsed: Double)? {
        let look = current.flatMap { $0.screen === screen ? $0 : nil }
        guard let start = look?.startedAt ?? screen.captureHintStart,
              let hint = LoomPointerLockPolicy.resolvedCaptureHint(screenHint: screen.inputCaptureHint, fallback: look == nil ? nil : hint) else { return nil }
        let elapsed = time - start
        return LoomCaptureHintPlan.isVisible(after: elapsed) ? (hint, elapsed) : nil
    }
}

extension Screen {
    func startsLook(at p: CGPoint, modifiers: UInt32) -> Bool {
        let hint = LoomPointerLockPolicy.resolvedCaptureHint(screenHint: inputCaptureHint, fallback: PointerLock.hint)
        guard LoomPointerLockPolicy.canBeginLock(
            lookHandlers: runtime.lookHandlers, alreadyLocked: PointerLock.current != nil, kind: .primaryDown, hasCaptureHint: hint != nil,
            hasDisallowedModifier: modifiers & 14 != 0, sameWindow: true, isKeyWindow: true, appActive: painter.isActive(),
            hasModal: top.showsMenu,
            playbackActive: true, visible: true, containsPoint: CGRect(origin: .zero, size: size).contains(p)
        ), let e = lookTarget(at: p) else { return false }
        return PointerLock.begin(e, on: self, at: p, time: clock.now)
    }

    func shows(_ e: Element) -> Bool {
        guard fieldIsVisible(e) else { return false }
        guard let parent else { return true }
        return parent.nested.values.contains { $0 === self } && hostElement.map(parent.shows) == true
    }

    func look(_ e: Element, _ arguments: [Value]) {
        guard let action = e.style.onLook else { return }
        painter.followsPointer = true
        runtime.perform(action: action, on: e, arguments: arguments)
        loom_host_redraw()
    }
}
