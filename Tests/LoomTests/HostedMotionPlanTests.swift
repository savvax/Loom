@testable import LoomCore
import XCTest

final class HostedMotionPlanTests: XCTestCase {
    private let size = CGSize(width: 80, height: 30)

    func testAViewScalesAroundItsMiddleOrItsPivot() {
        func shift(_ anchor: CGPoint, pivot: CGPoint? = nil) -> CGPoint {
            let scaled = LoomNativeMotion.scaledTransform(0.5, size: size, anchor: anchor, pivot: pivot)
            XCTAssertEqual([scaled.m11, scaled.m22], [0.5, 0.5])
            return CGPoint(x: scaled.m41, y: scaled.m42)
        }
        XCTAssertEqual(shift(CGPoint(x: 0.5, y: 0.5)), .zero)
        XCTAssertEqual(shift(.zero), CGPoint(x: 20, y: 7.5))
        XCTAssertEqual(shift(CGPoint(x: 0.5, y: 0), pivot: CGPoint(x: 80, y: 30)), CGPoint(x: 20, y: 15))
    }

    func testABrokenMotionOfAHostedViewIsRefused() throws {
        func curve(_ timing: String, _ points: [Value]? = nil) -> Value {
            .record(["duration": .double(0.4), "delay": .double(0.1), "timing": .string(timing)].merging(points.map { ["points": .list($0)] } ?? [:]) { $1 })
        }
        func row(_ motion: Value) -> [UInt8] {
            [NodeKind.media.rawValue, 2, 0, 0, 0, 0xff, 0x3f] + LoomRustPacket(motion).bytes.dropFirst(4)
                + [UInt8(PropKey.image.rawValue & 255), UInt8(PropKey.image.rawValue >> 8)] + LoomRustPacket(.string("clip")).bytes.dropFirst(4)
        }
        func decode(_ bytes: [UInt8]) -> Element? {
            var reader = LoomRustReader(bytes), style = Style()
            return reader.readLeaf(into: &style).map { Element.hostedLeaf(kind: $0.kind, style: style, font: $0.font, foreground: $0.foreground, size: .zero) }
        }
        let points: [Value] = [3, 1000, 500, 0.5].map(Value.double)
        let side: [String: Value] = ["slide": curve("spring", points), "scale": curve("bezier", points), "fade": curve("easeIn"), "x": .double(1), "y": .double(-1),
                                     "factor": .double(0.2), "duration": .double(0.4), "ownSizes": .bool(true), "growsFromPivot": .bool(true)]
        let motion: [String: Value] = ["enter": .record(side), "exit": .record(["fade": curve("linear"), "duration": .double(0.4)]), "move": curve("easeOut"), "glide": curve("easeInOut")]
        let whole = row(.record(motion)), style = try XCTUnwrap(decode(whole)).style, read = try XCTUnwrap(style.hostedMotion)
        XCTAssertEqual(style.image, "clip")
        XCTAssertEqual(read.enter?.slide, LoomCurve(kind: .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5), duration: 0.4, delay: 0.1))
        XCTAssertEqual(read.enter?.scale, LoomCurve(kind: .bezier(3, 1000, 500, 0.5), duration: 0.4, delay: 0.1))
        XCTAssertEqual(read.enter?.offset(in: size, flipped: false), CGPoint(x: 80, y: 30))
        XCTAssertEqual([read.enter?.factor, read.enter?.duration], [0.2, 0.4])
        XCTAssertEqual([read.enter?.growsFromPivot, read.exit?.growsFromPivot], [true, false])
        let written = try XCTUnwrap(decode(row(.record(["enter": .record(["x": .double(-7), "y": .double(12)])])))?.style.hostedMotion?.enter)
        XCTAssertEqual([true, false].map { written.offset(in: size, flipped: $0) }, [CGPoint(x: -7, y: 12), CGPoint(x: -7, y: -12)])
        XCTAssertEqual(read.exit?.fade, LoomCurve(kind: .timing("linear"), duration: 0.4, delay: 0.1))
        XCTAssertEqual([read.move, read.glide], ["easeOut", "easeInOut"].map { LoomCurve(kind: .timing($0), duration: 0.4, delay: 0.1) })
        for end in whole.indices {
            XCTAssertNil(decode(Array(whole[..<end])), "\(end)")
        }
        for (name, value) in [("enters", .record(side)), ("enter", .null), ("enter", .record(["speed": .double(1)])), ("exit", .record(["duration": .int(1)])), ("exit", .record(["ownSizes": .int(1)])),
                              ("move", .record(["timing": .double(1)])), ("move", curve("spring", Array(points.dropLast()))), ("move", curve("spring")), ("move", curve("bezier")), ("move", curve("swing")), ("move", .record(["duration": .double(0.4)])),
                              ("exit", .record(["growsFromPivot": .bool(false)])), ("glide", .double(1))] as [(String, Value)] {
            XCTAssertNil(decode(row(.record([name: value]))), "\(name) \(value)")
        }
    }
}
