import CLoomBridge
import Foundation
import LoomCore

enum LoomScrollFlightTiming {
    struct CriticalSpring: Equatable {
        let mass: CGFloat, stiffness: CGFloat, damping: CGFloat, initialVelocity: CGFloat
    }

    static func pinTrack(from: CGFloat, begin: TimeInterval, end: TimeInterval, progress: (TimeInterval) -> Double) -> (times: [TimeInterval], offsets: [CGFloat]) {
        let span = end - begin
        let steps = loom_pin_steps(span)
        let times = (0 ... steps).map { loom_pin_time(begin, span, $0, steps) }
        return (times, times.map { CGFloat(loom_pin_offset(from, progress($0 - begin))) })
    }

    static func criticalSpring(duration: Double, settle: Double = LoomLayerScrolling.scrollSettle) -> CriticalSpring {
        guard case let .spring(mass, stiffness, damping, _) = LoomScrollNavigationPlan.spring(duration: duration, settle: settle).kind else {
            return CriticalSpring(mass: 1, stiffness: 0, damping: 0, initialVelocity: 0)
        }
        return CriticalSpring(mass: CGFloat(mass), stiffness: CGFloat(stiffness), damping: CGFloat(damping), initialVelocity: 0)
    }
}
