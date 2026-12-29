enum ModalInteractionPolicy {
    enum CenterBranch: Equatable { case sheet, fullScreen, centered }
    enum LocalMonitorMask: Equatable { case keyDown, keyDownAndLeftMouseDown }

    static func passive(preserveFocus: Bool) -> Bool { preserveFocus }
    static func blocksScroll(redirectsMouse: Bool) -> Bool { !redirectsMouse }
    static func blocksInput(isClosing: Bool, preserveFocus: Bool) -> Bool { !isClosing && !preserveFocus }
    static func normalizedPresentation(visualEffect: Bool, contentBelow: Bool, redirectsMouse: Bool, preserveFocus: Bool) -> (visualEffect: Bool, contentBelow: Bool, redirectsMouse: Bool, releasesPointerLock: Bool) {
        guard !preserveFocus else { return (false, false, false, false) }
        return (visualEffect, contentBelow, redirectsMouse, true)
    }
    static func centerBranch(fullScreen: Bool, contentBelow: Bool, hasSheet: Bool) -> CenterBranch {
        if !fullScreen && !contentBelow && hasSheet { return .sheet }
        return fullScreen ? .fullScreen : .centered
    }
    static func eventBindingPlan(inputBound: Bool, hasOverlayPresentation: Bool, hasWindow: Bool, passive: Bool, redirectsMouse: Bool) -> (installWindowCloseObserver: Bool, tryWindowEscapeHandler: Bool, localMonitorMask: LocalMonitorMask?) {
        guard !inputBound else { return (false, false, nil) }
        let installWindowCloseObserver = !hasOverlayPresentation && hasWindow
        if passive { return (installWindowCloseObserver, false, nil) }
        return (installWindowCloseObserver, !redirectsMouse && hasWindow, redirectsMouse ? .keyDownAndLeftMouseDown : .keyDown)
    }
    static func canStartClose(isClosing: Bool) -> Bool { !isClosing }
    static func shouldTryCloseMorph(isCommon: Bool) -> Bool { isCommon }
    static func shouldDelayCloseFinish(duration: Double) -> Bool { duration > 0 }
}
