import XCTest
import LoomCore
@testable import LoomUI

final class MetalSegmentedPolicyTests: XCTestCase {
    func testEveryPlatterComesFromTheSharedControlScenes() throws {
        for size in MetalGlassSegmentSize.allCases {
            for dark in [false, true] {
                for key in [false, true] {
                    let scene = try XCTUnwrap(MetalGlassControlScenes.platter(size, dark: dark, key: key))
                    XCTAssertEqual(scene.name, "segmented_toolbar_\(size.rawValue)_3seg_\(dark ? "dark" : "light")_\(key ? "key" : "nonkey")")
                    let rim = try XCTUnwrap(scene.rim)
                    XCTAssertEqual([rim.opacity, rim.keyColor[3], rim.fillColor[3]], key ? [1, 1, 1] : [0, 0, 0], scene.name)
                    XCTAssertEqual(scene.elements.map { $0.frame }, [[0, 0] + scene.canvas], scene.name)
                }
            }
        }
    }
}
