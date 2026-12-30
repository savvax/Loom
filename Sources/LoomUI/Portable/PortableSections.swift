#if LOOM_PORTABLE
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomNavigation

extension LoomView { public static var isScrollInverted: Bool { LoomSwipeInput.isInverted } }

extension LoomSections.Host {
    func stop(_ index: Int) { contents[index]?.stopSliding() }
    func settlingX(_ index: Int) -> CGFloat? {
        guard let page = contents[index], page.isSliding else { return nil }
        LoomHostMotion.advance(to: LoomHostMotion.now())
        return page.isSliding ? page.shownFrame.minX : nil
    }

    func move(_ index: Int, to origin: CGPoint, completion: ((Bool) -> Void)? = nil) {
        guard let content = contents[index] else { return }
        let from = content.shownFrame.origin
        content.stopSliding()
        content.setFrameOrigin(origin)
        guard from != origin else { completion?(true); return }
        let spring = LoomAnimationTiming(kind: .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5), duration: LoomSections.settleDuration, delay: 0)
        content.slide(from: CGPoint(x: from.x - origin.x, y: from.y - origin.y), spring, completion: completion)
        if from.y == origin.y { content.sectionSpeed = releaseSpeed }
    }

    func preservePositionAnimation(from previous: LoomHostView?, to content: LoomHostView, placement: SectionPages.Placement) {
        guard let previous, LoomSectionsPlan.shouldPreserveRunningAnimation(isDetached: placement == .detached, hasRunningAnimation: previous.isSliding) else { return }
        content.takeSlide(from: previous)
    }
}

extension LoomSections { func configurePlatformHost() {} }
#endif
