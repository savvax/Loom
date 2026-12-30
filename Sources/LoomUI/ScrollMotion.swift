import CLoomBridge
import Foundation
import LoomCore

extension LoomView {
    public func scroll(_ e: Element, toOffset y: CGFloat, position: LoomScrollPosition? = nil, animated: Bool, duration: Double = 0.35, timing explicitTiming: LoomTiming? = nil, completion: ((Bool) -> Void)? = nil) {
        let isEnd = y > 0 && y == e.maxScrollOffset
        restSwiftScrolls()
        let old = e.scrollPosition, offset = LoomScrollNavigationPlan.clampedTarget(isEnd ? e.maxScrollOffset : y, maxOffset: e.maxScrollOffset)
        if position == nil, LoomScrollNavigationPlan.shouldIgnoreUnanimatedOverscroll(for: e, animated: animated, target: offset) { completion?(true); return }
        releaseHeldPositionForNavigation(e); layerScroll?.reset(e)
        let target = position.map { land($0, in: e) } ?? offset
        func finish(after interval: Double) {
            guard let completion else { return }
            scheduleScrollCompletion(interval) { [weak self, weak e] in
                guard let self, let e else { return completion(false) }
                let place = self.rustScrollSurface ? nil : position?.row.place(in: e, of: self.runtime)
                completion(LoomScrollNavigationPlan.isSettled(e.scrollPosition, target: place.map { $0.target ?? e.scrollPosition } ?? target))
            }
        }
        let decision = loom_scroll_decision(target, old, animated, duration)
        let by = CGFloat(decision.moveBy)
        if decision.wait, let flight = scrollFlight(of: e) { return finish(after: flight.remaining) }
        if let page = rustPage, page.isLive {
            let flight = page.jump(e, stop: true), height = e.frame.height, limit = e.maxScrollOffset
            guard decision.fly else { if position == nil { moveScroll(e, by: by) }; completion?(true); return }
            if position == nil { navigateScroll(e, by: by) }
            let shift = loom_scroll_jump_displacement(old, flight?.value ?? old, target, height, limit, flight != nil, e.scrollPosition, renderer.scale)
            if loom_scroll_install(shift, duration) { page.installJump(e, shift, duration, explicitTiming) }
            return finish(after: duration)
        }
        if position == nil { moveScroll(e, by: by) }
        completion?(true)
    }
    public func scrollFlight(of e: Element) -> (from: CGFloat, remaining: Double)? {
        rustScrollSurface ? rustPage?.jump(e).map { (CGFloat($0.value), $0.remaining) } : nil
    }
    public func restingScrollOffset(of e: Element) -> CGFloat { e.scrollPosition }
    func catchNavigation(_ e: Element) {
        if rustScrollSurface, let flight = rustPage?.jump(e, stop: true) { moveScroll(e, by: CGFloat(flight.value) - e.scrollPosition) }
    }
    func visibleOffsetY(_ e: Element) -> CGFloat {
        if e.kind == .hscroll { return 0 }
        return (rustScrollSurface ? rustPage?.jump(e).map { CGFloat($0.value) } : nil) ?? restingScrollOffset(of: e)
    }
    public func visualScrollOffset(of e: Element) -> CGPoint {
        if rustScrollSurface { return e.kind == .hscroll ? CGPoint(x: e.scrollPosition, y: 0) : CGPoint(x: 0, y: visibleOffsetY(e)) }
        return e.scrollOffset
    }
}
