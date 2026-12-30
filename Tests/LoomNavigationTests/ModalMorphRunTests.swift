import LoomCoreAnimation
@testable import LoomNavigation
import XCTest

final class ModalMorphRunTests: XCTestCase {
    private let control = CGRect(x: 10, y: 20, width: 40, height: 30)
    private let modal = CGRect(x: 100, y: 50, width: 300, height: 400)

    private func motion(opening: Bool = true) -> ModalMotion {
        ModalMotion(control: control, modal: modal, opening: opening)
    }

    func testAMorphNeedsMotionContentAndBothPlaces() {
        func starts(reducesMotion: Bool = false, hasContent: Bool = true, control: CGRect? = nil, modal: CGRect? = nil) -> Bool {
            ModalMorphRun.canStart(reducesMotion: reducesMotion, hasContent: hasContent, control: control ?? self.control, modal: modal ?? self.modal)
        }
        XCTAssertTrue(starts())
        XCTAssertFalse(starts(reducesMotion: true))
        XCTAssertFalse(starts(hasContent: false))
        XCTAssertFalse(starts(control: CGRect(x: 0, y: 0, width: 0.5, height: 20)))
        XCTAssertFalse(starts(control: CGRect(x: 0, y: 0, width: 20, height: 0.5)))
        XCTAssertFalse(starts(modal: CGRect(x: 0, y: 0, width: 0, height: 20)))
        XCTAssertFalse(starts(modal: CGRect(x: 0, y: 0, width: 20, height: 0)))
    }

    func testOnlyContentWithAVisiblePointMovesIntoTheMorph() {
        XCTAssertTrue(ModalMorphRun.movesContent(of: CGSize(width: 1, height: 1)))
        XCTAssertFalse(ModalMorphRun.movesContent(of: CGSize(width: 0.5, height: 40)))
        XCTAssertFalse(ModalMorphRun.movesContent(of: CGSize(width: 40, height: 0)))
    }

    func testAnOpeningMorphFinishesOnceAndShowsTheModal() {
        var run = ModalMorphRun(opening: true, landsLive: false)
        let playback = run.play(motion(), scale: 2)
        XCTAssertEqual(playback.duration, motion().duration * 2)
        let generation = run.generation
        XCTAssertTrue(run.isOpening)
        let stop = run.stop(generation)
        XCTAssertTrue(stop.current)
        XCTAssertEqual(stop.finish, .init(showsModal: true, removesBubble: true))
        XCTAssertFalse(run.isOpening)
        XCTAssertNil(run.stop(generation).finish)
        XCTAssertNil(run.cancel())
    }

    func testAClosingMorphKeepsItsLastFrameUntilTheOwnerRemovesIt() {
        var run = ModalMorphRun(opening: false, landsLive: false)
        _ = run.play(motion(opening: false), scale: 1)
        let generation = run.generation
        XCTAssertFalse(run.isOpening)
        let stop = run.stop(generation)
        XCTAssertTrue(stop.current)
        XCTAssertNil(stop.finish)
        XCTAssertEqual(run.cancel(), .init(showsModal: false, removesBubble: false))
    }

    func testAMorphOntoALiveControlRemovesTheBubble() {
        var run = ModalMorphRun(opening: false, landsLive: true)
        _ = run.play(motion(opening: false), scale: 1)
        let generation = run.generation
        XCTAssertEqual(run.stop(generation).finish, .init(showsModal: false, removesBubble: true))
    }

    func testAnAnimationReplacedByARetargetDoesNotFinishTheMorph() throws {
        var run = ModalMorphRun(opening: true, landsLive: false)
        let original = motion()
        _ = run.play(original, scale: 1)
        let first = run.generation
        let target = modal.insetBy(dx: 10, dy: 20)
        let next = try XCTUnwrap(run.retargeted(to: target) { (0.2, 0, 2) })
        XCTAssertEqual(next.modal, target)
        XCTAssertEqual(next.sample(at: 0).rect.midX, original.sample(at: 0.1 / original.duration).rect.midX, accuracy: 0.0001)
        _ = run.play(next, scale: 1)
        let second = run.generation
        XCTAssertFalse(run.stop(first).current)
        XCTAssertEqual(run.stop(second).finish, .init(showsModal: true, removesBubble: true))
    }

    func testACancelledMorphIgnoresItsAnimation() {
        var run = ModalMorphRun(opening: true, landsLive: false)
        _ = run.play(motion(), scale: 1)
        let generation = run.generation
        XCTAssertEqual(run.cancel(), .init(showsModal: true, removesBubble: true))
        XCTAssertFalse(run.stop(generation).current)
    }

    func testOnlyARunningOpeningMorphIsRetargeted() {
        let target = modal.insetBy(dx: 10, dy: 20)
        func time() -> ModalMotion.Timing {
            XCTFail("The time of a morph that cannot be retargeted is not read")
            return (0, 0, 1)
        }
        var opening = ModalMorphRun(opening: true, landsLive: false)
        XCTAssertNil(opening.retargeted(to: target, timing: time))
        XCTAssertEqual(opening.play(motion(), scale: 0).count, 2)
        XCTAssertNil(opening.retargeted(to: modal, timing: time))
        XCTAssertNil(opening.retargeted(to: CGRect(x: 0, y: 0, width: 0, height: 9), timing: time))
        _ = opening.stop(opening.generation)
        XCTAssertNil(opening.retargeted(to: target, timing: time))
        var closing = ModalMorphRun(opening: false, landsLive: false)
        _ = closing.play(motion(opening: false), scale: 1)
        XCTAssertNil(closing.retargeted(to: target, timing: time))
    }
}
