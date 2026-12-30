import Foundation

package enum LoomRaisedPlane: CaseIterable {
    case below, above

    package static let belowZ: CGFloat = -1000

    package var fillsHost: Bool { self == .below }
    package var answers: Bool { self != .below }

    package func takesPress(isHidden: Bool, isOwned: Bool) -> Bool {
        answers && isOwned && !isHidden
    }
}
