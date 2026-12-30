import CLoomBridge
import Foundation

private extension LoomControlRect {
    init(_ frame: CGRect) {
        self.init(x: frame.origin.x, y: frame.origin.y, width: frame.size.width, height: frame.size.height)
    }

    var frame: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

package typealias ModalMotion = LoomModalMotion

extension LoomModalMotion {
    package typealias Timing = (now: Double, begin: Double, scale: Double)

    package init(control: CGRect, modal: CGRect, opening: Bool, startingFrame: CGRect? = nil) {
        self = loom_modal_motion(LoomControlRect(control), LoomControlRect(modal), opening, LoomControlRect(startingFrame ?? modal))
    }

    package var modal: CGRect { target.frame }

    package func sample(at fraction: Double) -> (rect: CGRect, sizeFraction: CGFloat) {
        let sample = loom_modal_sample(self, fraction)
        return (sample.rect.frame, sample.fraction)
    }
}
