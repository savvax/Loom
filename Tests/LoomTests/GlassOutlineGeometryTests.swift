import Foundation
import LoomCore
import XCTest

final class GlassOutlineGeometryTests: XCTestCase {
    func testEveryVerbCrossesTheBridge() throws {
        var content = VectorContent()
        content.verbs = [VectorVerb.move, .line, .quad, .cubic, .close].map(\.rawValue)
        content.points = [0, 0, 8, 0, 8, 4, 8, 8, 4, 8, 2, 8, 0, 8]
        var node = VectorNode()
        node.verbCount = 5
        let box = CGRect(x: 1, y: 1, width: 2, height: 2), rect = CGRect(x: 0, y: 0, width: 4, height: 4)
        let fitted = try XCTUnwrap(GlassOutlineGeometry.fit(content, node, into: box))
        XCTAssertEqual(fitted.steps, [.move([1, 1]), .line([3, 1]), .quad([3, 2], [3, 3]), .cubic([2, 3], [1.5, 3], [1, 3]), .close])
        XCTAssertEqual(fitted.box, box)
        let outline = GlassOutlineGeometry.outline(steps: fitted.steps, box: box, rect: rect, origin: .zero, scale: 1)
        XCTAssertEqual(outline.steps, fitted.steps)
        let square: [UInt8] = [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0]
        XCTAssertEqual(outline.coverage?(4, 4), square)
    }
}
