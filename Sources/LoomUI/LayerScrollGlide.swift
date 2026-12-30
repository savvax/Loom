import CLoomBridge
import Foundation
import LoomGeometry
import LoomCore

extension LoomLayerScrollMotion {
    var glideTime: TimeInterval {
        if let now = glide.now { return now() }
        let now = LoomHostClock.now
        guard let clock = view?.frameClock, clock.frameTarget > 0 else { return now }
        return LoomScrollGlideTimingPlan.advancedFrameTarget(target: clock.frameTarget, now: now, period: clock.framePeriod)
    }

    func glideFrames(at t: TimeInterval) -> LoomGlideFrames {
        if glide.now != nil { return LoomGlideFrames(phase: t, period: LoomGlidePlan.replayFramePeriod) }
        let rate = view?.screenRate ?? LoomView.mainScreenRate, period = loom_glide_period(Double(rate))
        guard let clock = view?.frameClock, clock.frameTarget > 0 else { return LoomGlideFrames(phase: t, period: period) }
        return LoomGlideFrames(phase: clock.frameTarget, period: period)
    }

    func tickGlide() -> Bool {
        guard glide.owned else { return false }
        view?.restSwiftScrolls()
        guard let e = glide.element, e.rendered, view?.rustScrollSurface == true else {
            LoomGlideTrace.log("stop reason=element-gone")
            finishGlideStream(); return false
        }
        let t = glideTime, maxY = e.maxScrollOffset
        rebaseGlide(e)
        guard let plan = glide.plan, let tick = plan.tick(at: t, current: e.scrollPosition, limit: maxY, prepare: true) else {
            finishGlideStream(); return false
        }
        lastInput = LoomHostClock.now
        if tick.done {
            LoomGlideTrace.log("finish rest=\(LoomGlideTrace.f(plan.rest)) model=\(LoomGlideTrace.f(e.scrollOffset.y))")
            _ = setGlideModel(e, tick)
            glide.lastModel = e.scrollPosition
            glide.plan = nil; finishGlideStream()
            return true
        }
        glide.settingModel = true
        let inner = setGlideModel(e, tick)
        glide.settingModel = false
        rebaseGlide(e, by: inner)
        glide.lastModel = e.scrollPosition
        return true
    }

    func rebaseGlide(_ e: Element, by delta: CGFloat? = nil) {
        let maxY = e.maxScrollOffset
        let step = loom_glide_drift(glide.owned, glide.element === e, glide.settingModel, e.scrollPosition, glide.lastModel, delta ?? 0, delta != nil, maxY, glide.lastMaxY)
        guard step.translate else { return }
        (glide.lastModel, glide.lastMaxY) = (e.scrollPosition, maxY)
        glide.plan = glide.plan?.translated(by: CGFloat(step.moved), maxY: maxY)
    }

    private func setGlideModel(_ e: Element, _ tick: LoomGlideTick) -> CGFloat {
        let y = CGFloat(tick.offset)
        var inner: CGFloat = 0
        if tick.elastic {
            place(e, y)
        } else if tick.position {
            e.scrollOffset.y = y
            place(e, y, force: true)
            inner = loom_glide_shift(e.scrollPosition, y)
        }
        movedUnderPointer = e
        view?.scrollBar(of: e)?.flashIndicator()
        return inner
    }

    func stopGlide(touching: Bool, at sampleTime: TimeInterval? = nil, reason: @autoclosure () -> String = "") {
        guard glide.owned else { return }
        if LoomGlideTrace.enabled, let e = glide.element {
            LoomGlideTrace.log("stop reason=\(reason()) touching=\(touching) at=\(LoomGlideTrace.f(glide.plan?.offset(at: glideTime) ?? e.scrollOffset.y)) model=\(LoomGlideTrace.f(e.scrollOffset.y))")
        }
        let element = glide.element, previous = glide.lastModel, plan = glide.plan
        glide.release()
        guard let e = element, e.rendered, view?.rustScrollSurface == true else { return }
        let s = state(e), sample = plan?.offset(at: sampleTime ?? glide.now?() ?? LoomHostClock.now)
        let tick = loom_glide_caught(e.scrollPosition, previous, sample ?? 0, sample != nil, e.maxScrollOffset)
        LoomFrameCommit.frame(bracket: true) { _ = setGlideModel(e, tick) }
        latched = nil; endLive(s, e)
        let rebound = loom_glide_recover(e.scrollPosition, e.maxScrollOffset, touching)
        if rebound.isFinite, !startPhysicsGlide(e, velocity: 0) { place(e, rebound, force: true) }
    }

    private func finishGlideStream() {
        LoomGlideTrace.log("stream.end model=\(glide.element.map { LoomGlideTrace.f($0.scrollPosition) } ?? "-")")
        guard let e = glide.element else { glide.release(); return }
        let s = state(e); glide.release(); latched = nil; endLive(s, e)
        view?.renderer.updatePostponedImages()
    }

    func resetGlide(_ e: Element) {
        guard glide.element === e else { return }
        stopGlide(touching: true, reason: "programmatic-scroll")
    }
}

extension LoomView {
    @_spi(LoomBench) public func setGlideReplayClock(_ clock: (() -> TimeInterval)?) { layerScrollMotion.glide.now = clock }
    @_spi(LoomBench) public func stepGlideReplay(_ interval: TimeInterval) { layerScrollMotion.tick(interval) }

    public static var glideAnimationKey: String { LoomLayerScrolling.glideKey }

    public func glidePath(of e: Element) -> LoomGlidePath? {
        rustPage.flatMap { $0.isLive ? LoomRowPins.flightPath(of: e, page: $0) : nil }
    }
}
