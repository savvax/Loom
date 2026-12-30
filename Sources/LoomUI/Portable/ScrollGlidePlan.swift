import CLoomBridge
import Foundation
import LoomCore
@_exported import enum LoomCore.LoomGlideFollow
@_exported import struct LoomCore.LoomRowMotionPlan
@_exported import struct LoomCore.LoomRowMotionPolicy
@_exported import enum LoomCore.LoomRowMotionRuntimePlan

public enum LoomScrollElasticity { case automatic, none }

public enum LoomLayerScrolling {
    static let liveEndDelay: Double = 0.05
    static let scrollSettle = LoomScrollNavigationPlan.settle
    static let logsMomentum = ProcessInfo.processInfo.environment["LOOM_MOMENTUM_LOG"] == "1"

    @_spi(LoomTools) public static func wheelDistance(_ event: LoomInputEvent, strip: Element? = nil) -> CGFloat {
        loom_wheel_distance(event.scrollingDeltaX, event.scrollingDeltaY, event.hasPreciseScrollingDeltas, strip != nil,
                            Double(strip?.scrollPosition ?? 0), Double(strip?.furthestScrollOffset ?? 0), strip?.style.stripWheel ?? false,
                            strip?.style.stripPassesWheel ?? false, strip?.rightToLeft ?? false, strip?.isPager ?? false)
    }
}

enum LoomScrollCourse {
    case drag(from: CGFloat, velocity: CGFloat)
    case glide(LoomGlidePlan)

    func speed(at now: TimeInterval) -> CGFloat {
        switch self {
        case let .drag(_, velocity): return abs(velocity)
        case let .glide(plan): return plan.speed(at: now)
        }
    }

    func stay(from top: CGFloat, to bottom: CGFloat, in clipHeight: CGFloat, at now: TimeInterval) -> TimeInterval {
        switch self {
        case let .drag(from, velocity): return loom_course_time(0, from, velocity, top, bottom, clipHeight, now)
        case let .glide(plan): return plan.stay(top, bottom, clipHeight, now) ?? .infinity
        }
    }
}

final class LoomLayerGlide {
    weak var element: Element?
    var owned = false, settingModel = false, plan: LoomGlidePlan?
    var lastModel: CGFloat = 0, lastMaxY: CGFloat = 0
    var now: (() -> TimeInterval)?

    var wantsFrame: Bool { owned }

    func release() {
        (owned, plan) = (false, nil)
        LoomTraceClock.glideActive = false
    }
}
