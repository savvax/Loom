@testable import LoomCore
import XCTest

final class RaisedPlaneTests: XCTestCase {
    func testOnlyAShownAndOwnedPlaneAboveTakesPresses() {
        for plane in LoomRaisedPlane.allCases {
            XCTAssertFalse(plane.takesPress(isHidden: true, isOwned: true))
            XCTAssertFalse(plane.takesPress(isHidden: false, isOwned: false))
            XCTAssertEqual(plane.takesPress(isHidden: false, isOwned: true), plane == .above)
        }
    }

    func testOnlyThePlaneBelowIsSilentAndFillsItsHost() {
        XCTAssertEqual(LoomRaisedPlane.allCases.map(\.answers), [false, true])
        XCTAssertEqual(LoomRaisedPlane.allCases.map(\.fillsHost), [true, false])
    }
}
