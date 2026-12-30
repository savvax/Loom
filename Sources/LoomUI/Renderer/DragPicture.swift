import Foundation
import LoomCore

extension Screen {
    public func dragPicture() -> (FlightPicture, CGRect)? {
        guard let e = heldElement, let picture = FlightPicture.taken(of: e, in: self, withPadding: false) else { return nil }
        return (picture, layer(e).then(placement).bounds(CGRect(origin: .zero, size: e.layerFrame.size)))
    }
}
