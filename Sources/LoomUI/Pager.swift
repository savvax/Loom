import Foundation
import LoomCore

extension LoomView {
    func endGlide(of pager: Element) -> CGFloat? {
        guard rustScrollSurface, window?.isVisible == true, var slide = rustPage?.slidePosition(pager) else { return nil }
        return slide.double().map { CGFloat($0) }
    }
    func layOutHeldChanges() {
        revealsHeldLayouts = true; updateNow()
        guard revealsHeldLayouts else { return }
        revealsHeldLayouts = false; _ = layoutPage(in: bounds.size)
    }
}
