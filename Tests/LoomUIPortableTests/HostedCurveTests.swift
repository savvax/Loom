@testable import LoomCore
import XCTest
@testable import LoomUI

final class HostedCurveTests: XCTestCase {
    func testABlurStopsAtTheLimitOfItsDocument() {
        XCTAssertEqual(LoomTrust.allCases.map(\.blurLimit), [30, 200, 200])
        XCTAssertEqual(LoomTrust.allCases.map { LoomLimits.of($0).blur }, [30, 200, 200])
    }

    func testTheCurvesOfHostedViewsKeepTheirShape() {
        func progress(_ kind: LoomCurve.Kind, _ part: Double) -> Double { LoomCurve(kind: kind, duration: 0.3, delay: 0).progress(at: 0.3 * part) }
        XCTAssertEqual(progress(.spring(mass: 5, stiffness: 900, damping: 88, springDuration: 0.8560375970676438), 0.5), 1.027215, accuracy: 1e-6)
        XCTAssertEqual(progress(.spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5), 0.5), 0.942038, accuracy: 1e-6)
        XCTAssertEqual(progress(.timing("linear"), 0.25), 0.25)
        XCTAssertEqual(progress(.timing("easeOut"), 0.5), 0.684643, accuracy: 1e-6)
    }
}
