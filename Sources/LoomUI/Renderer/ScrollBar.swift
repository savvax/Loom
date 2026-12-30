import CLoomBridge
import Foundation
import LoomCore

final class ScrollBar {
    typealias Track = LoomScrollTrack

    private(set) weak var shown: Element?
    private(set) weak var held: Element?
    private(set) var isPressed = false
    var isFrozen = false

    var canShow: Bool {
        return !isFrozen
    }

    static func scrolls(_ e: Element) -> Bool { e.kind == .scroll || e.kind == .tokenField && !e.style.disabled }

    static func style(for e: Element) -> LoomScrollIndicator.Style? { e.kind == .scroll ? LoomScrollIndicator.style : nil }

    func show(_ e: Element?) -> Element? {
        guard shown !== e else { return nil }
        defer { shown = e }
        return shown
    }

    func press(in screen: Screen) -> Element? {
        release()
        guard screen.drawsRustPage, var reply = screen.runtime.request([.string("pressedBar")], observing: true),
              let id = reply.integer(8), let node = reply.count(), let grabs = reply.byte(),
              let e = screen.runtime.projectedElement(instance: id), e.node == Int32(truncatingIfNeeded: node) else { return nil }
        isPressed = true
        held = grabs != 0 ? e : nil
        return e
    }

    func letGo() { held = nil }
    func release() { (held, isPressed, isFrozen) = (nil, false, false) }
}

extension LoomScrollTrack {
    init?(_ e: Element) {
        guard ScrollBar.scrolls(e), e.style.scrollIndicators else { return nil }
        self.init(e, style: ScrollBar.style(for: e), margin: e.kind == .tokenField ? 2 : 0, fixedWidths: e.kind == .tokenField ? (6, 8) : nil)
    }
}
