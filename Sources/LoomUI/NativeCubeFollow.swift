import Foundation
import LoomCore

extension LoomView {
    func followCubes(_ slots: LoomPageSlots) {
        guard !cubeFollowers.isEmpty || runtime.document.uses(.cube) else { return }
        var followers: [ObjectIdentifier: LoomNativeControl] = [:], progress: [UInt64: CGFloat] = [:]
        for slot in slots.mounts.values {
            guard let face = slot.cube, let control = nativeControl(for: slot.element) else { continue }
            if control.view.layer == nil { control.view.wantsLayer = true }
            guard let layer = control.view.layer else { continue }
            let state = face.state, box = state.box.map { $0.offsetBy(dx: face.frame.minX, dy: face.frame.minY) } ?? face.frame
            let pose = { self.nativeLayerTransform(LoomCubeGeometry.transform(state: state, face: face.index, at: $0, in: box), for: control) }
            let opacity = state.faceOpacity(face.index, at: state.progress)
            LoomCubeTurn.place(layer, transform: pose(state.progress), opacity: opacity)
            if let from = cubeProgress[face.container], state.shouldSettle(from: from) {
                LoomCubeTurn.settle(layer, from: from, to: state.progress, fade: (state.faceOpacity(face.index, at: from), opacity), pose: pose)
            } else if !state.settle {
                LoomCubeTurn.cancel(layer)
            }
            followers[ObjectIdentifier(control.view)] = control
            progress[face.container] = state.progress
        }
        leaveCubes(slots)
        (cubeFollowers, cubeProgress) = (followers, progress)
    }

    func leaveCubes(_ slots: LoomPageSlots) {
        guard !cubeFollowers.isEmpty else { return }
        let kept = Set(slots.mounts.values.compactMap { $0.cube == nil ? nil : nativeControl(for: $0.element).map { ObjectIdentifier($0.view) } })
        for (key, control) in cubeFollowers where !kept.contains(key) {
            control.view.layer.map(LoomCubeTurn.end)
            cubeFollowers[key] = nil
        }
    }
}
