public enum LoomAnimationProperty: Hashable {
    case positionX, positionY, opacity

    func constrained(_ value: Double) -> Double {
        self == .opacity ? min(1, max(0, value)) : value
    }
}

public struct LoomLayerState: Equatable {
    public var positionX: Double
    public var positionY: Double
    public var opacity: Double

    public init(positionX: Double = 0, positionY: Double = 0, opacity: Double = 1) {
        self.positionX = positionX
        self.positionY = positionY
        self.opacity = opacity
    }

    public subscript(property: LoomAnimationProperty) -> Double {
        get {
            switch property {
            case .positionX: return positionX
            case .positionY: return positionY
            case .opacity: return opacity
            }
        }
        set {
            switch property {
            case .positionX: positionX = newValue
            case .positionY: positionY = newValue
            case .opacity: opacity = newValue
            }
        }
    }
}

public final class LoomAnimationLayer {
    weak var timeline: LoomAnimationTimeline?
    package internal(set) var place: UInt64?
    var running = 0
    public internal(set) var model: LoomLayerState
    public internal(set) var presentation: LoomLayerState
    public var isAttached: Bool { timeline != nil }

    package func synchronizeRenderer(_ body: () -> Void) {
        timeline?.performDelivery(body)
    }

    init(_ state: LoomLayerState, timeline: LoomAnimationTimeline) {
        var initial = state
        if !initial.positionX.isFinite { initial.positionX = 0 }
        if !initial.positionY.isFinite { initial.positionY = 0 }
        initial.opacity = state.opacity.isFinite ? LoomAnimationProperty.opacity.constrained(state.opacity) : 1
        self.timeline = timeline
        model = initial
        presentation = initial
    }

    deinit { if let place { timeline?.forget(place) } }
}

public struct LoomAnimationUpdate {
    public let layer: LoomAnimationLayer
    public let property: LoomAnimationProperty
    public let value: Double
}

public struct LoomAnimationKeyframe {
    public let time: Double
    public let value: Double
}
