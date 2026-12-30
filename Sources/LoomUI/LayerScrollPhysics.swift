import CLoomBridge
import Foundation
import LoomCore

extension LoomLayerScrollMotion {
    func traceInput(_ event: LoomInputEvent) {
        let sample = event.loomTrackpadSample, now = LoomHostClock.now
        LoomGlideTrace.log("input phase=\(sample.phase) momentum=\(sample.momentum) dy=\(LoomGlideTrace.f(CGFloat(-sample.y))) raw=\(LoomGlideTrace.f(CGFloat(-sample.rawY))) count=\(sample.count) precise=\(event.hasPreciseScrollingDeltas ? 1 : 0) t=\(String(format: "%.4f", sample.time - LoomTraceClock.origin)) age=\(String(format: "%.1f", (now - sample.time) * 1000)) touched=\(touchedScroll == nil ? 0 : 1) glide=\(glide.owned ? 1 : 0)")
    }

    func absorbSystemMomentum(_ event: LoomInputEvent, _ policy: LoomWheelPolicy) -> Bool {
        let momentum = event.eventMomentum
        guard policy.momentum else { return false }
        if LoomLayerScrolling.logsMomentum {
            NSLog("loom.momentum t=%.5f dy=%.3f momentum=%lu glide=%d", event.timestamp, Double(-event.scrollingDeltaY), momentum.rawValue, glide.owned ? 1 : 0)
        }
        guard glide.owned, trackpad != nil else { return true }
        trackpad?.receive(event.loomTrackpadSample, momentum: true)
        guard policy.momentumEnded, let e = glide.element, let model = trackpad else { return true }
        let now = glide.now?() ?? LoomHostClock.now
        if model.freezes(e.scrollPosition) {
            let sampleTime = glide.now == nil ? glide.plan?.momentumEndSampleTime(at: now) ?? now : now
            stopGlide(touching: true, at: sampleTime, reason: "system-momentum-end")
        }
        return true
    }

    func beginTrackpad(_ e: Element, _ sample: LoomTrackpad.Sample) {
        let scale = max(1, view?.rustScrollSurface == true ? view?.renderer.scale ?? 2 : 2)
        trackpad = LoomTrackpad(sample, track(e), e.scrollPosition, scale)
        (trackpadElement, trackpadGestureEnded) = (e, false)
    }

    func synchronizeDeferredTrackpad() {
        let step = loom_wheel_sync(trackpadDirty, trackpadElement?.rendered == true)
        guard step != 0 else { return }
        trackpadDirty = false
        guard step == 2, let e = trackpadElement else { return }
        synchronizeTrackpad(e)
    }

    func synchronizeTrackpad(_ e: Element) {
        trackpadDirty = false
        if let trackpad { move(e, with: trackpad) }
    }

    private func move(_ e: Element, with trackpad: LoomTrackpad, lift: Bool = false) {
        guard let view else { return }
        let step = trackpad.step(track(e), e.scrollPosition, lift: lift)
        guard step.by != 0 else { return }
        if step.place { place(e, step.origin) } else { view.scrollByUser(e, by: step.by) }
        movedUnderPointer = e
        view.scrollBar(of: e)?.flashIndicator()
    }

    func releaseTrackpad(_ e: Element, _ s: State) {
        guard let trackpad else { return scheduleLiveEnd(s, e) }
        trackpadGestureEnded = true
        move(e, with: trackpad, lift: true)
        let seed = CGFloat(trackpad.releaseVelocity)
        let recovery = loom_wheel_release(e.scrollPosition, e.maxScrollOffset, seed)
        if !recovery.isNaN, startPhysicsGlide(e, velocity: seed) { return }
        if recovery.isFinite { place(e, recovery, force: true) }
        scheduleLiveEnd(s, e)
    }

    @discardableResult
    func startPhysicsGlide(_ e: Element, velocity v: CGFloat) -> Bool {
        guard let view else { return false }
        guard e.rendered, e.kind != .hscroll, view.rustScrollSurface else { return false }
        if glide.owned { stopGlide(touching: true, reason: "release") }
        let t = glide.now?() ?? LoomHostClock.now, model = e.scrollPosition
        let plan = track(e).glide(at: t, from: model, velocity: v, scale: view.renderer.scale, frames: glideFrames(at: t))
        guard loom_glide_runs(plan.finish, t) else { return false }
        glide.release()
        (glide.element, glide.owned) = (e, true)
        (glide.lastModel, glide.lastMaxY) = (model, e.maxScrollOffset)
        glide.plan = plan
        (LoomTraceClock.glideActive, gliding, lastInput) = (true, true, LoomHostClock.now)
        if LoomGlideTrace.enabled {
            LoomGlideTrace.log("physics v=\(String(format: "%.1f", Double(v))) model=\(LoomGlideTrace.f(model)) rest=\(LoomGlideTrace.f(plan.rest)) bounce=\(plan.bounceTime.map { String(format: "%.3f", $0 - t) } ?? "-") finish=\(String(format: "%.3f", plan.finish - t))")
        }
        LoomFrameCommit.frame(bracket: true) { _ = tickGlide() }
        startFrames()
        return true
    }
}
