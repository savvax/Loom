import AppKit
import LoomCore
import LoomCoreAnimation

public extension LoomFrameRatePreference {
    @available(macOS 12.0, *)
    var range: CAFrameRateRange { CAFrameRateRange(minimum: minimum, maximum: maximum, preferred: preferred) }
}

@available(macOS 14.0, *)
private final class LoomCADisplayLink: NSObject, LoomDisplayLink {
    private let step: (LoomFrameTick) -> Void
    private var link: CADisplayLink?

    init(_ step: @escaping (LoomFrameTick) -> Void) {
        self.step = step
    }

    func start(_ make: (Any, Selector) -> CADisplayLink) -> LoomCADisplayLink {
        let link = make(self, #selector(fire(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
        return self
    }

    func setRate(_ rate: LoomFrameRatePreference?) {
        let range = rate?.range ?? .default
        if let link, link.preferredFrameRateRange != range { link.preferredFrameRateRange = range }
    }

    func invalidate() {
        link?.invalidate()
        link = nil
    }

    @objc private func fire(_ link: CADisplayLink) {
        step(LoomFrameTick(timestamp: link.timestamp, target: link.targetTimestamp, duration: link.duration))
    }
}

extension NSScreen: LoomFrameScreen {
    public var frameRate: Int {
        if #available(macOS 12.0, *) { return maximumFramesPerSecond }
        return 60
    }

    public func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        guard #available(macOS 14.0, *) else { return nil }
        return LoomCADisplayLink(step).start { displayLink(target: $0, selector: $1) }
    }
}

extension NSView: LoomFrameHost {
    public var frameWindow: LoomHostWindow? { window }
    public var frameScreenRate: Int? { window?.screen?.frameRate }

    public func showsFrames(ignoringOcclusion: Bool) -> Bool {
        guard let window else { return false }
        return (ignoringOcclusion || window.occlusionState.contains(.visible)) && !window.isMiniaturized && !isHiddenOrHasHiddenAncestor && !bounds.isEmpty
    }

    public func makeDisplayLink(_ step: @escaping (LoomFrameTick) -> Void) -> LoomDisplayLink? {
        guard #available(macOS 14.0, *) else { return nil }
        return LoomCADisplayLink(step).start { displayLink(target: $0, selector: $1) }
    }

    public func observeFrameWindow(_ window: LoomHostWindow, _ changed: @escaping () -> Void) -> () -> Void {
        LoomPlatformScreens.observe([NSWindow.didChangeOcclusionStateNotification, NSWindow.didMiniaturizeNotification, NSWindow.didDeminiaturizeNotification, NSWindow.didChangeScreenNotification], on: window, changed)
    }
}

public enum LoomPlatformScreens {
    public static let givesPassedTime = false

    public static var current: LoomFrameScreen? {
        NSApp?.keyWindow?.screen ?? NSApp?.mainWindow?.screen ?? NSScreen.main
    }

    package static var main: LoomFrameScreen? { NSScreen.main }

    public static func observe(_ changed: @escaping () -> Void) -> () -> Void {
        observe([NSWindow.didBecomeKeyNotification, NSWindow.didChangeScreenNotification, NSApplication.didChangeScreenParametersNotification], on: nil, changed)
    }

    public static func observeVisibility(of window: LoomHostWindow, _ changed: @escaping () -> Void) -> () -> Void {
        observe([NSWindow.didChangeOcclusionStateNotification, NSWindow.didMiniaturizeNotification, NSWindow.didDeminiaturizeNotification], on: window, changed)
    }

    static func observe(_ names: [Notification.Name], on object: Any?, _ changed: @escaping () -> Void) -> () -> Void {
        let center = NotificationCenter.default
        let observers = names.map { center.addObserver(forName: $0, object: object, queue: .main) { _ in changed() } }
        return { observers.forEach(center.removeObserver) }
    }
}

extension CALayer: LoomAnimatedLayer {
    private static let pausedSpeedKey = "loomPausedSpeed"

    public func pauseAnimations() {
        let now = convertTime(CACurrentMediaTime(), from: nil)
        setValue(NSNumber(value: speed), forKey: Self.pausedSpeedKey)
        speed = 0
        timeOffset = now
    }

    public func resumeAnimations() {
        guard speed == 0 else { return }
        let paused = timeOffset
        let restored = takePausedSpeed()
        speed = 1
        timeOffset = 0
        beginTime = 0
        let now = convertTime(CACurrentMediaTime(), from: nil)
        speed = restored
        beginTime = LoomInactivePausePolicy.resumedBeginTime(now: now, pausedOffset: paused, speed: restored)
    }

    public func resetAnimations() {
        guard speed == 0 else { return }
        speed = takePausedSpeed()
        timeOffset = 0
        beginTime = 0
    }

    public func holdAnimations(at time: Double) {
        speed = 0
        timeOffset = time
    }

    public func timingTracks(for keys: [String]) -> [LoomAnimationTimingTrack] {
        let now = CACurrentMediaTime(), rate = convertTime(now + 1, from: nil) - convertTime(now, from: nil)
        return keys.compactMap { animation(forKey: $0) }.map { animation in
            LoomAnimationTimingTrack(
                repeatCount: Double(animation.repeatCount),
                repeatDuration: animation.repeatDuration,
                autoreverses: animation.autoreverses,
                speed: Double(animation.speed) * rate,
                startTime: animation.beginTime == 0 ? nil : convertTime(animation.beginTime, to: nil),
                duration: animation.duration
            )
        }
    }

    private func takePausedSpeed() -> Float {
        let paused = (value(forKey: Self.pausedSpeedKey) as? NSNumber)?.floatValue
        setValue(nil, forKey: Self.pausedSpeedKey)
        return LoomInactivePausePolicy.restoredSpeed(paused)
    }
}

package enum LoomBackdropFilter {
    package static func colorControls(saturation: CGFloat, brightness: CGFloat) -> NSObject? {
        CIFilter(name: "CIColorControls", parameters: [kCIInputSaturationKey: saturation, kCIInputBrightnessKey: brightness])
    }
}

public enum LoomAlphaFilter {
    public static func morphology(_ radius: CGFloat) -> NSObject? {
        CIFilter(name: radius < 0 ? "CIMorphologyMinimum" : "CIMorphologyMaximum", parameters: [kCIInputRadiusKey: abs(radius)])
    }

    static func gaussianBlur(_ radius: CGFloat, name: String? = nil) -> NSObject? {
        let filter = CIFilter(name: "CIGaussianBlur", parameters: [kCIInputRadiusKey: radius])
        if let name { filter?.name = name }
        return filter
    }

    public static func blur(_ radius: CGFloat) -> NSObject? { gaussianBlur(radius) }

    public static func matrix(gain: CGFloat, bias: CGFloat, red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0) -> NSObject? {
        let zero = CIVector(x: 0, y: 0, z: 0, w: 0)
        return CIFilter(name: "CIColorMatrix", parameters: [
            "inputRVector": zero, "inputGVector": zero, "inputBVector": zero,
            "inputAVector": CIVector(x: 0, y: 0, z: 0, w: gain), "inputBiasVector": CIVector(x: red, y: green, z: blue, w: bias)
        ])
    }

    public static func clamp() -> NSObject? { CIFilter(name: "CIColorClamp") }
}

public typealias LoomLayerPlaybackTarget = LoomKeyframePlaybackTarget<CALayer>

public extension CALayer {
    var shownCornerRadius: CGFloat { (presentation() ?? self).cornerRadius }

    var loomContinuousCorners: Bool {
        get {
            if #available(macOS 10.15, *) { return cornerCurve == .continuous }
            return false
        }
        set {
            if #available(macOS 10.15, *) { cornerCurve = newValue ? .continuous : .circular }
        }
    }

    func loomCopyCornerCurve(from other: CALayer) {
        if #available(macOS 10.15, *) { cornerCurve = other.cornerCurve }
    }
}

public extension CGColor {
    static var loomSecondaryLabel: CGColor { NSColor.secondaryLabelColor.cgColor }
}

public extension NSAppearance {
    static func loom(dark: Bool) -> NSAppearance? {
        if #available(macOS 10.14, *) { return NSAppearance(named: dark ? .darkAqua : .aqua) }
        return NSAppearance(named: dark ? .vibrantDark : .aqua)
    }

    var loomIsDark: Bool {
        if #available(macOS 10.14, *) { return bestMatch(from: [.darkAqua, .aqua]) == .darkAqua }
        return name == .vibrantDark
    }
}

public enum LoomSelectionColors {
    public static var inactive: CGColor { NSColor.lightGray.cgColor }
    public static var system: CGColor { NSColor.selectedTextBackgroundColor.cgColor }
}

extension CGColor {
    package var native: NSColor { NSColor(cgColor: self) ?? .clear }
}
