import Foundation
import LoomCore
import XCTest

final class MenuMotionTests: XCTestCase {
    private let shape = CGRect(x: 10, y: 20, width: 200, height: 100)
    private let complete: Value = [1, 1, 1, 1]

    private func reveal(_ frames: [Value], band: Value = 0.25) -> LoomMenuReveal {
        LoomMenuReveal(["frames": .list(frames), "band": band])
    }

    func testDocumentFramesControlTheClipAndMirrorTheFadeBand() {
        let plan = reveal([[0.25, 0.5, 0.75, 0.125], complete])
        let count = plan.frameCount(duration: 0.25)
        guard count == 2 else { return XCTFail("Expected two document frames, got \(count)") }
        let first = plan.frame(at: 0, count: count, shape: shape, leading: true, upper: false)
        XCTAssertEqual(first.rect, CGRect(x: 10, y: 70, width: 50, height: 50))
        XCTAssertEqual(first.opacity, 0.75)
        let fade = plan.fade(at: 0, upper: false)
        XCTAssertEqual(fade.start, CGPoint(x: 0.5, y: 0.875))
        XCTAssertEqual(fade.end, CGPoint(x: 0.5, y: 0.625))
        XCTAssertEqual(plan.fade(at: 1, upper: true).end, CGPoint(x: 0.5, y: 1.25))
    }

    func testInvalidSamplesDiscardTheEntirePlan() {
        for sample in [[0, 0, 0], [1, 1.1, 1, 1], [1, 1, .double(.nan), 1]] as [Value] {
            XCTAssertEqual(reveal([complete, sample, complete]), LoomMenuReveal(nil))
        }
    }

    func testBubbleFramesGrowFromTheGivenScaleAndSettleOnTheRestingCorner() {
        let bubble = LoomMenuBubble(fromScale: 0.4, restingRadius: 12, size: CGSize(width: 200, height: 61))
        XCTAssertTrue(bubble.morphsCorner)
        XCTAssertEqual(bubble.frames.first, LoomMenuBubble.frame(at: 0, fromScale: 0.4, restingRadius: 12, size: CGSize(width: 200, height: 61)))
        XCTAssertEqual(bubble.frames.last, .init(fraction: 1, scale: 1, opacity: 1, radius: 12))
        XCTAssertFalse(LoomMenuBubble(fromScale: 0.4, restingRadius: 12, size: CGSize(width: 200, height: 24)).morphsCorner)
    }

    func testPlanOpensFromTheCornerNearestTheAnchorAndTiesGoToTheTopLeading() throws {
        let motion = LoomMenuReveal(nil)
        func first(_ x: CGFloat, _ y: CGFloat) throws -> CGRect {
            try XCTUnwrap(motion.plan(anchor: CGPoint(x: x, y: y), shape: shape, duration: 0.25)?.rects.first)
        }
        XCTAssertEqual(try first(110, 70), CGRect(x: 10, y: 20, width: 100, height: 30))
        XCTAssertEqual(try first(110.5, 70), CGRect(x: 110, y: 20, width: 100, height: 30))
        XCTAssertEqual(try first(110, 70.5), CGRect(x: 10, y: 90, width: 100, height: 30))
        let plan = try XCTUnwrap(motion.plan(anchor: .zero, shape: shape, duration: 0.25))
        XCTAssertEqual(plan.fractions.count, 31)
        XCTAssertEqual(plan.opacities.count, 31)
        XCTAssertEqual(plan.rects.last, shape)
        XCTAssertNil(plan.fade)
    }

    func testPlanCarriesTheDocumentFadeAndRejectsEmptyShapesOrDurations() throws {
        let motion = LoomMenuMotion(show: -1, hide: 0.15, reveal: ["frames": [[0.25, 0.5, 0.75, 0.125], complete], "band": 0.25])
        XCTAssertEqual(motion.show, 0)
        XCTAssertEqual(motion.hide, 0.15)
        let fade = try XCTUnwrap(motion.reveal.plan(anchor: CGPoint(x: 0, y: 100), shape: shape, duration: 0.2)?.fade)
        XCTAssertEqual(fade.starts, [CGPoint(x: 0.5, y: 0.875), CGPoint(x: 0.5, y: 0)])
        XCTAssertEqual(fade.ends, [CGPoint(x: 0.5, y: 0.625), CGPoint(x: 0.5, y: -0.25)])
        XCTAssertNil(motion.reveal.plan(anchor: .zero, shape: shape, duration: 0))
        XCTAssertNil(motion.reveal.plan(anchor: .zero, shape: CGRect(x: 0, y: 0, width: 0, height: 10), duration: 0.2))
        XCTAssertNil(motion.reveal.plan(anchor: .zero, shape: CGRect(x: 0, y: 0, width: 10, height: 0), duration: 0.2))
    }
}
