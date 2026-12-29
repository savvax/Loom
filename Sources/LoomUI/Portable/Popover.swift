import Foundation
import LoomBridge
import LoomCore

extension LoomView {
    public func visiblePopoverAnchor(_ id: String) -> CGRect? { try? popoverTarget(id).rect }

    public func popoverLocation(_ id: String) -> (() -> CGRect?)? { try? requiredPopoverLocation(id) }

    public func requiredPopoverLocation(_ id: String) throws -> () -> CGRect? {
        guard window != nil else { throw LoomPageFailure.unavailable }
        let held = try popoverTarget(id).receipt
        return { [weak self, windowAttachment] in
            guard let self, self.windowAttachment == windowAttachment else { return nil }
            return try? self.popoverTarget(id, holding: held).rect
        }
    }

    func popoverTarget(_ id: String, holding receipt: Value? = nil) throws -> (rect: CGRect, receipt: Value) {
        guard !isHiddenOrHasHiddenAncestor else { throw LoomPageFailure.absent }
        guard let page = presentedPage else { throw LoomPageFailure.pending }
        let slide = pageSlide
        func handle(_ generation: UInt64, _ identity: UInt64) -> Value { .list([.int(Int(truncatingIfNeeded: generation)), .int(Int(truncatingIfNeeded: identity))]) }
        var scope = receipt ?? (runtime.isHandlingDirectInput ? .string("opening") : .null)
        #if os(macOS) && !LOOM_PORTABLE
        if receipt == nil, let opening = rustPage?.openingIdentity(id) { scope = handle(page.id, opening) }
        #endif
        var reader = try LoomRustReader(page.observation([.string("popoverAnchor"), .string(id), slide.0, .double(slide.1), scope]))
        guard let generation = reader.integer(8), let identity = reader.integer(8), let frame = reader.rect(), reader.isAtEnd else { throw LoomBridgeError.failed }
        let rect = viewRect(fromProjection: frame).intersection(visibleRect)
        guard !rect.isEmpty else { throw LoomPageFailure.absent }
        return (rect, handle(generation, identity))
    }
}
