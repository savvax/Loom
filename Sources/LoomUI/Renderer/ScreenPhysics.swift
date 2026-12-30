import Foundation
import LoomUI

enum BodyPointer: Int { case down = 4, drag, up, cancel }

extension Screen {
    #if LOOM_PORTABLE
    public var effectBudget: LoomEffectBudget? { hostingView?.effectBudget }
    #endif

    #if LOOM_PORTABLE
    func setPhysicsBudget() -> Bool {
        runtime.setPhysicsBudget(effectBudget, focused: painter.isActive() && painter.glass.keyWindow(), visible: loomIsVisible)
    }
    #endif

    @discardableResult func bodyPointer(_ phase: BodyPointer, _ p: CGPoint) -> Bool {
        #if LOOM_PORTABLE
        guard drawsRustPage, painter.bodies != nil else { return false }
        return hostedPage?.physicsPointer(phase.rawValue, p) == true
        #else
        return false
        #endif
    }
}
