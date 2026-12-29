#if (DEBUG || LOOM_BENCH) && os(macOS)
import Foundation

@_spi(LoomBench) public final class LoomBenchDriver {
    private let view: LoomView
    private let clock: LoomFrameClock

    public init(view: LoomView, framesPerSecond: Int, from start: CFTimeInterval) {
        self.view = view
        clock = view.frameClock ?? LoomFrameClock(view: view)
        view.frameClock = clock
        clock.drive(period: 1 / Double(max(1, framesPerSecond)), from: start)
    }

    public func advance(to target: CFTimeInterval) {
        clock.advanceManual(to: target)
    }
}
#endif
