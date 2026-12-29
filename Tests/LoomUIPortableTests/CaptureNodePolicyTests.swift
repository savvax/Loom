import XCTest
import LoomCore
@testable import LoomUI

final class CaptureNodePolicyTests: XCTestCase {
    private final class Contents {}

    func testClassifyPrefersSkipThenShapeThenGradientThenPlain() {
        XCTAssertNil(LoomCaptureNodePolicy.classify(isSkippedLayer: true, isShapeLayer: true, isGradientLayer: true))
        XCTAssertEqual(LoomCaptureNodePolicy.classify(isSkippedLayer: false, isShapeLayer: true, isGradientLayer: true), .shape)
        XCTAssertEqual(LoomCaptureNodePolicy.classify(isSkippedLayer: false, isShapeLayer: false, isGradientLayer: true), .gradient)
        XCTAssertEqual(LoomCaptureNodePolicy.classify(isSkippedLayer: false, isShapeLayer: false, isGradientLayer: false), .plain)
    }

    func testResolveContentsReturnsTheFirstAvailableSource() {
        let reusable = Contents()
        let unsupported = Contents()
        let rendered = Contents()
        let cases: [(shown: Contents?, drawn: Contents?, expected: Contents?, calls: [String])] = [
            (reusable, rendered, reusable, ["canReuse"]),
            (unsupported, rendered, rendered, ["canReuse", "draw"]),
            (unsupported, nil, nil, ["canReuse", "draw"]),
            (nil, rendered, nil, [])
        ]
        for sample in cases {
            var calls: [String] = []
            let contents = LoomCaptureNodePolicy.resolveContents(
                sample.shown,
                canReuse: {
                    calls.append("canReuse")
                    return $0 === reusable
                },
                draw: {
                    calls.append("draw")
                    return sample.drawn
                }
            )
            XCTAssertTrue(contents === sample.expected)
            XCTAssertEqual(calls, sample.calls)
        }
    }
}
