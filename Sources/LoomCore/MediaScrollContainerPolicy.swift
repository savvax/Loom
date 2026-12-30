import Foundation

package enum LoomMediaScrollContainerPolicy {
    package enum Insertion {
        case belowOverlay, top
    }

    package static func insertion(overlayAttached: Bool) -> Insertion {
        overlayAttached ? .belowOverlay : .top
    }

    package static func plane(overlay: Bool, above: Bool) -> LoomScrollPlane {
        if overlay { return .overlay }
        return above ? .above : .media
    }

    package static func follow(contentOrigin: CGPoint, contentSize: CGSize, currentFrame: CGRect) -> CGRect? {
        let frame = CGRect(origin: contentOrigin, size: contentSize)
        return frame == currentFrame ? nil : frame
    }

    package static func glideCover(_ covered: ClosedRange<CGFloat>, reaching rows: ClosedRange<CGFloat>, in height: CGFloat) -> ClosedRange<CGFloat>? {
        let top = max(0, rows.lowerBound), bottom = min(height, rows.upperBound)
        guard top < bottom, top < covered.lowerBound || bottom > covered.upperBound else { return nil }
        let spare = (bottom - top) / 2
        return max(0, top - spare)...min(height, bottom + spare)
    }

    package static func newRows(_ rows: ClosedRange<CGFloat>, besides covered: ClosedRange<CGFloat>) -> [ClosedRange<CGFloat>] {
        guard rows.overlaps(covered) else { return [rows] }
        var fresh: [ClosedRange<CGFloat>] = []
        if rows.lowerBound < covered.lowerBound { fresh.append(rows.lowerBound...covered.lowerBound) }
        if rows.upperBound > covered.upperBound { fresh.append(covered.upperBound...rows.upperBound) }
        return fresh
    }

    package static func allowsRaisedHost(isVerticalScroll: Bool, attached: Bool, mediaFollowsScroll: Bool, hostedViewsFollowScroll: Bool) -> Bool {
        isVerticalScroll && attached && (mediaFollowsScroll || hostedViewsFollowScroll)
    }
}
