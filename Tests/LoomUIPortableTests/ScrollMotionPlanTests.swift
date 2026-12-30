import XCTest
import LoomGeometry
@testable import LoomUI

final class ScrollMotionPlanTests: XCTestCase {
    func testTheScreenRateFallsBackToSixty() {
        let fallbackRate: Int = LoomScrollMotionPlan.resolvedScreenRate(nil)
        XCTAssertEqual(fallbackRate, 60)
        let explicitRate: Int = LoomScrollMotionPlan.resolvedScreenRate(120)
        XCTAssertEqual(explicitRate, 120)
    }
}
