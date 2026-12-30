import CLoomBridge
import LoomCore
import Foundation
import LoomGeometry

enum LoomScrollMotionPlan {
    static func resolvedScreenRate(_ rate: Int?) -> Int {
        loom_scroll_rate(rate ?? 0, rate != nil)
    }
}
