import CLoomBridge
import Foundation

public enum LoomScrollGlideTimingPlan {
    public static func advancedFrameTarget(target: Double, now: Double, period: Double) -> Double {
        loom_glide_frame(target, now, period)
    }
}
