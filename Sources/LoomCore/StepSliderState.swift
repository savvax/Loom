import CLoomBridge
import Foundation

public struct LoomStepSliderState {
    private var state = LoomStepState()

    public init() {}

    public var current: Int { state.current }
    public var tracking: Bool { state.pressed }
    public var target: CGFloat { loom_step_target(state) }

    public func position(at time: TimeInterval) -> CGFloat { loom_step_place(state, time) }

    private mutating func apply(_ change: LoomStepChange) -> LoomStepChange {
        state = change.state
        return change
    }

    public mutating func show(_ value: Double, count: Int, changed: Bool, at time: TimeInterval) -> Bool {
        apply(loom_step_show(state, value, count, changed, time)).accepted
    }

    public mutating func step(_ delta: Int) -> Int? {
        let change = apply(loom_step_nudge(state, delta))
        return change.accepted ? change.index : nil
    }
}
