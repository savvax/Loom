@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class ScrubTests: ScreenTestCase {
    override var size: CGSize { CGSize(width: 216, height: 60) }

    private func open(_ slider: String) throws -> Screen {
        try super.open("""
        state position = 0
        state off = false
        state shown = true
        VStack(alignment: .leading, spacing: 0) {
            if shown { \(slider).frame(width: 216, height: 40)
                .onScrub { emit("scrub", phase, value) }
                .onChange { emit("change", newValue) }
                .disabled(off) }
        }
        """)
    }

    private func at(_ x: Double, _ y: Double = 20) -> CGPoint { CGPoint(x: 8 + x, y: y) }

    func testControlWidthOptionChangesScrubValuesWithoutChangingProgress() throws {
        for useControlWidth in [false, true] {
            for live in [false, true] {
                let option = useControlWidth ? ", \"scrubUsesControlWidth\": true" : ""
                let screen = try open("Slider(position, min: 0, max: 100, lineWidth: 3).linear([\"live\": \(live)\(option)]).padding(h: 8)")
                var samples: [[Value]] = []
                screen.hear { name, args in samples.append(name == "scrub" ? args : [.string(name)] + args) }

                let start = at(46)
                screen.move(start, held: false)
                XCTAssertEqual(samples, [[.string("hover"), .double(useControlWidth ? 25 : 23)]])
                screen.down(start, button: 0, clicks: 1, modifiers: 0)
                samples.removeAll()

                let point = at(47.25)
                let progress = 47.25 / 200.0
                let preview = (useControlWidth ? 55.25 / 216 : progress) * 100
                screen.move(point, held: true)
                XCTAssertEqual(samples, [
                    [.string("hover"), .double(preview)],
                    live ? [.string("change"), .double(progress * 100)] : [.string("move"), .double(preview)],
                ])
                XCTAssertEqual(screen.painter.scrub?.fraction, live ? nil : progress)
                samples.removeAll()

                screen.up(point, button: 0, clicks: 1, modifiers: 0)
                XCTAssertEqual(samples, [[.string("end"), .null], [.string("change"), .double(progress * 100)], [.string("move"), .null]])
            }
        }
    }
}
