import CLoomBridge
import LoomCore
import Foundation
import LoomCoreAnimation

typealias ModalMorphRun = LoomModalRun

extension LoomModalRun {
    struct Finish: Equatable {
        let showsModal: Bool, removesBubble: Bool
    }

    init(opening: Bool, landsLive: Bool) { self = loom_modal_run(opening, landsLive) }

    static func movesContent(of size: CGSize) -> Bool {
        loom_nav_moves(size.width, size.height)
    }

    static func canStart(reducesMotion: Bool, hasContent: Bool, control: CGRect, modal: CGRect) -> Bool {
        loom_nav_morph(reducesMotion, hasContent, .init(control), .init(modal))
    }

    mutating func play(_ motion: ModalMotion, scale: Double) -> LoomModalPlayback {
        loom_modal_run_play(&self, motion, scale)
    }

    func retargeted(to modal: CGRect, timing: () -> ModalMotion.Timing) -> ModalMotion? {
        guard loom_modal_retarget(self, .init(modal), 0, 0, 1).duration >= 0 else { return nil }
        let time = timing()
        return loom_modal_retarget(self, .init(modal), time.now, time.begin, time.scale)
    }

    mutating func stop(_ generation: UInt64) -> (current: Bool, finish: Finish?) {
        complete(generation, cancel: false)
    }

    mutating func cancel() -> Finish? { complete(generation, cancel: true).finish }

    private mutating func complete(_ generation: UInt64, cancel: Bool) -> (current: Bool, finish: Finish?) {
        let result = loom_modal_run_finish(&self, generation, cancel)
        return (!result.outdated, result.restore ? Finish(showsModal: result.show, removesBubble: result.remove) : nil)
    }
}
