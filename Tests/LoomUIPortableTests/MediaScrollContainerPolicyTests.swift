import LoomCore
@testable import LoomUI
import XCTest

final class MediaScrollContainerPolicyTests: XCTestCase {
    func testPlaneOrderAndAttachment() {
        typealias Policy = LoomMediaScrollContainerPolicy
        XCTAssertEqual(Policy.insertion(overlayAttached: true), .belowOverlay)
        XCTAssertEqual(Policy.insertion(overlayAttached: false), .top)
        XCTAssertEqual(Policy.plane(overlay: true, above: true), .overlay)
        let frame = CGRect(x: 2, y: 4, width: 10, height: 20)
        XCTAssertNil(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: frame))
        XCTAssertEqual(Policy.follow(contentOrigin: frame.origin, contentSize: frame.size, currentFrame: .zero), frame)
        XCTAssertTrue(Policy.allowsRaisedHost(isVerticalScroll: true, attached: true, mediaFollowsScroll: false, hostedViewsFollowScroll: true))
        XCTAssertFalse(Policy.allowsRaisedHost(isVerticalScroll: true, attached: false, mediaFollowsScroll: true, hostedViewsFollowScroll: true))
    }

    func testAGlideCoversTheRowsAheadOnceAndNamesOnlyTheNewOnes() {
        typealias Policy = LoomMediaScrollContainerPolicy
        XCTAssertNil(Policy.glideCover(100...300, reaching: 120...280, in: 1000))
        XCTAssertNil(Policy.glideCover(0...200, reaching: -80...120, in: 1000))
        XCTAssertNil(Policy.glideCover(800...1000, reaching: 1000...1200, in: 1000))
        XCTAssertEqual(Policy.glideCover(0...200, reaching: 0...500, in: 1000), 0...750)
        XCTAssertEqual(Policy.glideCover(800...1000, reaching: 600...900, in: 1000), 450...1000)
        XCTAssertEqual(Policy.newRows(0...750, besides: 0...200), [200...750])
        XCTAssertEqual(Policy.newRows(450...1000, besides: 800...1000), [450...800])
        XCTAssertEqual(Policy.newRows(100...900, besides: 300...500), [100...300, 500...900])
        XCTAssertEqual(Policy.newRows(600...900, besides: 0...200), [600...900])
    }
}
