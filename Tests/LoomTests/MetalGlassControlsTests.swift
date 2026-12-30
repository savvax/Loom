import Foundation
import LoomCore
import XCTest

final class MetalGlassControlsTests: XCTestCase {
    func testReleaseNotifiesBeforeNextPressAndCanChangeSelection() {
        let layout = MetalGlassSegmentedLayout(labels: ["A", "B", "C"], advances: [20, 40, 60], size: .large)
        let lens = MetalGlassSegmentedLens(layout: layout)
        let x = Double(layout.pillFrames[2].midX)
        lens.latency.selectionJump = 0.001
        var changes: [Int] = []
        lens.onSelectionChange = { [unowned lens] index in
            XCTAssertFalse(lens.pressing)
            XCTAssertEqual(lens.selected, index)
            changes.append(index)
            lens.setSelected(1, animated: false, time: 0.101)
        }
        lens.mouseDown(x: x, time: 0)
        lens.mouseUp(x: x, time: 0.1)
        XCTAssertTrue(changes.isEmpty)
        lens.mouseDown(x: 4, time: 0.101)
        XCTAssertEqual(changes, [2])
        XCTAssertTrue(lens.pressing)
        XCTAssertEqual(lens.selected, 1)
        XCTAssertEqual(lens.state(at: 0.101).rect, layout.pillFrames[1])
        lens.cancel(time: 0.2)
        XCTAssertEqual(lens.state(at: 3).rect, layout.pillFrames[1])
        XCTAssertEqual(changes, [2])
    }

    func testFinishingAReleaseDoesNotFlushTheNextGestureInItsCallback() {
        let layout = MetalGlassSegmentedLayout(labels: ["A", "B", "C"], advances: [20, 40, 60], size: .large)
        let x = layout.pillFrames.map { Double($0.midX) }
        for press in [true, false] {
            let lens = MetalGlassSegmentedLens(layout: layout)
            var changes: [Int] = []
            lens.onSelectionChange = { [unowned lens] index in
                changes.append(index)
                guard index == 1 else { return }
                lens.mouseDown(x: x[2], time: 0.101)
                lens.mouseUp(x: x[2], time: 0.101)
            }
            lens.mouseDown(x: x[1], time: 0)
            lens.mouseUp(x: x[1], time: 0.1)
            if press { lens.mouseDown(x: x[0], time: 0.101) }
            else { lens.setSelected(0, animated: false, time: 0.101) }
            XCTAssertEqual(changes, [1])
            XCTAssertEqual(lens.selected, press ? 1 : 0)
            XCTAssertEqual(lens.pressing, press)
            XCTAssertEqual(lens.state(at: 0.107).selected, 2)
            XCTAssertEqual(changes, [1, 2])
        }
    }

    func testReplacingLayoutClearsPendingReleaseAndUsesMeasuredFrames() {
        let layout = MetalGlassSegmentedLayout(labels: ["A", "B", "C"], advances: [20, 40, 60], size: .large)
        let lens = MetalGlassSegmentedLens(layout: layout, selected: 2)
        lens.frameGrid = .init(origin: 0, period: 0.01)
        lens.onSelectionChange = { _ in XCTFail("A replaced layout has no pending release") }
        lens.pointerMoved(x: 5, time: 0)
        lens.mouseDown(x: 5, time: 0)
        lens.mouseUp(x: 5, time: 0.1)
        var next = MetalGlassSegmentedLayout(labels: ["X", "Y"], advances: [10, 55], size: .regular)
        next.pillFrames[1].origin.x += 3
        lens.setLayout(next)
        XCTAssertEqual(lens.selected, 1)
        XCTAssertEqual(lens.releasedSelection, 0)
        XCTAssertEqual(lens.state(at: 3).rect, next.pillFrames[1])
        lens.mouseDown(x: 5, time: 4)
        lens.mouseDragged(x: 45, time: 4.1)
        XCTAssertTrue(lens.state(at: 4.2).clonesGrouped)
        lens.setLayout(.init(labels: [], advances: [], size: .regular))
        XCTAssertFalse(lens.pressing)
        XCTAssertEqual(lens.state(at: 5).rect, .zero)
        XCTAssertFalse(lens.state(at: 5).animating)
    }

    func testPressReplaysEveryDragWhenTheFrameGridArrives() {
        var grid = MetalGlassSegmentedLens.FrameGrid(origin: 0, period: 0.01)
        for k in 1...12 { grid.noteFrame(target: Double(k) / 100, timestamp: Double(k - 1) / 100) }
        func trace(grid: MetalGlassSegmentedLens.FrameGrid?) -> MetalGlassPress {
            var press = MetalGlassPress(width: 128, height: 36)
            press.frameGrid = grid
            press.press(at: .zero, time: 0)
            for k in 1...4100 {
                press.drag(to: CGPoint(x: Double(k % 60), y: 7), time: Double(k) / 100000)
            }
            press.endPress(at: press.pointer, time: 0.045)
            return press
        }
        let waiting = trace(grid: nil), expected = trace(grid: grid)
        var replay = waiting
        replay.follow(grid)
        XCTAssertNotEqual(waiting.scale.startTime, replay.scale.startTime)
        XCTAssertEqual(replay.scale, expected.scale)
        for k in 0...120 { XCTAssertEqual(replay.state(at: Double(k) / 300), expected.state(at: Double(k) / 300)) }
        XCTAssertNil(waiting.frameGrid)
    }

    func testLongPressDropsOnlyItsOwnCopyAndSkipsTheNextLift() {
        var held = MetalGlassPress(width: 230, height: 36)
        held.releaseCutoff = MetalGlassPress.releaseCutoff(width: 230)
        held.press(at: .zero, time: 0)
        var copy = held
        copy.endPress(at: .zero, time: 0.41)
        XCTAssertTrue(held.pressed)
        XCTAssertTrue(copy.droppedOnRelease)
        XCTAssertTrue(copy.nextPressUnanimated)
        copy.press(at: .zero, time: 0.42)
        XCTAssertFalse(copy.nextPressUnanimated)
        XCTAssertEqual(copy.scale.value(at: 0.42), held.pressedScale)
        XCTAssertFalse(held.droppedOnRelease)
    }

    func testSegmentQueriesRespectEditedFramesAndLabelCount() {
        var layout = MetalGlassSegmentedLayout(labels: ["a", "b"], advances: [12, 14, 16], size: .extraLarge)
        layout.pillFrames[1] = CGRect(x: 55, y: 6, width: 39, height: 22)
        layout.controlSize.width = 120
        layout.textWidths[1] = 15
        XCTAssertEqual(layout.labelTextBox(1).minX, 67)
    }

    func testPressInteractionKeepsItsTimingAndReleaseState() {
        var p = MetalGlassPress(width: 200, height: 60)
        p.press(at: CGPoint(x: 100, y: 30), time: 1)
        XCTAssertEqual(p.state(at: 1.001).scale, 1)
        XCTAssertGreaterThan(p.state(at: 1.2).scale, 1.005)
        XCTAssertGreaterThan(p.state(at: 1.2).glowOpacity, 0)
        p.endPress(at: CGPoint(x: 100, y: 30), time: 1.3)
        XCTAssertFalse(p.state(at: 4).active)
    }

    func testControlScenesRemainAvailable() {
        XCTAssertEqual(MetalGlassControlScenes.names.count, 13)
        XCTAssertEqual(MetalGlassControlScenes.scene("xl_light_key")?.elements.first?.frame[3], 36)
        XCTAssertNotNil(MetalGlassControlScenes.scene("lens")?.foreground)
    }
}
