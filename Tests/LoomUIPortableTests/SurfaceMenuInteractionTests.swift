import Foundation
import LoomCore
import XCTest

final class SurfaceMenuInteractionTests: XCTestCase {
    func testSamplingACopyDoesNotAdvanceOrReconfigureTheLiveMenu() {
        var live = LoomSurfaceMenu(source: CGRect(x: 314, y: 278, width: 54, height: 54),
                                   destination: CGRect(x: 118, y: 278, width: 250, height: 230), destinationRadius: 32, rowCount: 5)
        live.open()
        var sample = live
        sample.advance(by: 0.4)
        sample.select(2)
        XCTAssertTrue(live.isPresented)
        XCTAssertEqual(live.time, 0)
        XCTAssertEqual(live.takeEvents(), [.opened])
        XCTAssertEqual(sample.takeEvents(), [.opened, .selected(2), .dismissed])
        var other = live
        other.settings.rowHeight = 20
        let point = CGPoint(x: 150, y: 340)
        XCTAssertEqual(other.row(at: point), 2)
        XCTAssertEqual(live.row(at: point), 1)
    }
}
