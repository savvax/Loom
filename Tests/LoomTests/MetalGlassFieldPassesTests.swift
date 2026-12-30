import Foundation
import LoomCore
import XCTest

final class MetalGlassFieldPassesTests: XCTestCase {
    private typealias SDF = MetalGlassPathSDF

    private let triangle: [MetalGlassPathSDF.Step] = [.move([10, 10]), .line([50, 10]), .line([30, 40]), .close]
    private let long: [MetalGlassPathSDF.Step] = [.move([0, 0])] + (1...3000).map { .line([Double($0 % 97), Double($0 % 89)]) }

    func testAShortOutlineIsMeasuredExactly() {
        let plan = MetalGlassFieldPasses(steps: triangle, width: 64, height: 48)
        XCTAssertFalse(plan.floods)
        XCTAssertEqual(plan.images, [.distance, .across, .blurred])
        XCTAssertEqual(plan.passes, [.exact([10, 10, 50, 10, 50, 10, 30, 40, 30, 40, 10, 10]), .blur([1, 0, 3.2], from: .distance, into: .across),
                                     .blur([0, 1, 3.2], from: .across, into: .blurred), .gradients])
    }

    func testALongOrEmptyOutlineIsFlooded() {
        for steps in [long, []] {
            let plan = MetalGlassFieldPasses(steps: steps, width: 9, height: 6)
            XCTAssertTrue(plan.floods)
            XCTAssertEqual(plan.images, [.distance, .seeds, .spareSeeds, .across, .blurred])
            XCTAssertEqual(plan.passes, [
                .edges(into: .seeds), .jump(8, from: .seeds, into: .spareSeeds), .jump(4, from: .spareSeeds, into: .seeds),
                .jump(2, from: .seeds, into: .spareSeeds), .jump(1, from: .spareSeeds, into: .seeds), .nearest(from: .seeds),
                .blur([1, 0, 3.2], from: .distance, into: .across), .blur([0, 1, 3.2], from: .across, into: .blurred), .gradients,
            ])
        }
    }

    func testTheFieldIsReadFromTheSeedsOfTheLastJump() {
        for (side, last) in [(3, MetalGlassFieldPasses.Image.seeds), (5, .spareSeeds), (9, .seeds), (17, .spareSeeds)] {
            let passes = MetalGlassFieldPasses(steps: long, width: side, height: 3).passes
            XCTAssertTrue(passes.contains(.nearest(from: last)), "\(side)")
            var written: MetalGlassFieldPasses.Image?
            for case let .jump(_, from, into) in passes {
                XCTAssertNotEqual(from, into)
                if let written { XCTAssertEqual(from, written) }
                written = into
            }
            XCTAssertEqual(written, last, "\(side)")
        }
    }

    func testAnOutlineIsFloodedWhenTheImageMakesItTooExpensive() throws {
        let zigzag: [MetalGlassPathSDF.Step] = [.move([0, 0])] + (1...199).map { .line([Double($0), Double($0 % 2)]) } + [.close]
        let exact = MetalGlassFieldPasses(steps: zigzag, width: 1000, height: 1000)
        XCTAssertEqual(exact.passes.compactMap { if case let .exact(outline) = $0 { return outline.count / 4 } else { return nil } }, [200])
        XCTAssertFalse(exact.floods)
        XCTAssertTrue(MetalGlassFieldPasses(steps: zigzag, width: 1001, height: 1000).floods)
    }

    func testEveryImageOfAPassIsListedOnce() {
        for steps in [triangle, long] {
            let plan = MetalGlassFieldPasses(steps: steps, width: 40, height: 40)
            var used: [MetalGlassFieldPasses.Image] = [.distance]
            for pass in plan.passes {
                switch pass {
                case .exact, .gradients: break
                case let .edges(into): used.append(into)
                case let .jump(_, from, into), let .blur(_, from, into): used += [from, into]
                case let .nearest(from): used.append(from)
                }
            }
            for image in used { XCTAssertEqual(plan.images.filter { $0 == image }.count, 1, "\(image)") }
            XCTAssertEqual(plan.images.map(plan.index), Array(plan.images.indices))
        }
    }

    func testTheDistanceRangeFollowsTheShorterSide() {
        XCTAssertEqual(SDF.distances(side: 100, dark: false).zero, SDF.margin(m: 100))
        XCTAssertEqual(SDF.distances(side: 100, dark: true).zero, SDF.margin(m: 100, dark: true))
        XCTAssertEqual(SDF.distances(side: 100, dark: true).one, -50)
    }

    private func union(_ members: [(CGRect, CGSize)], _ rect: CGRect, scale: Double = 2) -> MetalGlassFieldUnion? {
        MetalGlassFieldUnion(members.map { (rect: $0.0, shape: $0.1) }, rect: rect, smoothness: 16, clamp: 24, scale: scale)
    }

    func testMembersArePlacedFromTheTopOfTheGroup() throws {
        let rect = CGRect(x: -10, y: 20, width: 200, height: 100)
        let group = try XCTUnwrap(union([(CGRect(x: -10, y: 20, width: 80, height: 60), CGSize(width: 50, height: 30)),
                                         (CGRect(x: 90, y: 50, width: 100, height: 70), CGSize(width: 44, height: 70)),
                                         (CGRect(x: 40, y: 30, width: 20, height: 20), CGSize(width: 90, height: 31))], rect))
        XCTAssertEqual([group.width, group.height], [400, 200])
        XCTAssertEqual(group.parts.map { [$0.width, $0.height] }, [[160, 120], [200, 140], [40, 40]])
        XCTAssertEqual(group.parts.map(\.parameters), [[0, 80, 16, 24], [200, 0, 16, 24], [100, 140, 16, 24]])
        XCTAssertEqual(group.distances.zero, 24)
        XCTAssertEqual(group.distances.one, -15)
    }

    func testEveryMemberIsAddedToWhatTheOnesBeforeItLeft() throws {
        let member = (CGRect(x: 0, y: 0, width: 20, height: 20), CGSize(width: 10, height: 10))
        for count in 1...5 {
            let group = try XCTUnwrap(union(Array(repeating: member, count: count), CGRect(x: 0, y: 0, width: 50, height: 50)))
            var filled = 0
            for part in group.parts {
                XCTAssertEqual(part.from, filled)
                XCTAssertNotEqual(part.into, part.from)
                filled = part.into
            }
            XCTAssertEqual(group.result, filled, "\(count)")
        }
    }

    func testAGroupThatCannotBeDrawnHasNoPlan() {
        let rect = CGRect(x: 0, y: 0, width: 50, height: 50), size = CGSize(width: 10, height: 10)
        XCTAssertNil(union([], rect))
        XCTAssertNotNil(union([(rect, size)], rect))
    }

    func testARoundedMemberIsMeasuredFromItsCentre() {
        let element = MetalGlassElement(frame: [30, 40, 60, 20], cornerRadius: 10)
        let values = MetalGlassPathSDF.roundedParameters(element, in: CGRect(x: 10, y: 15, width: 100, height: 70), pixel: 2)
        let a = MetalGlassPacker.sdfArgs(element)
        XCTAssertEqual(values, [-50, 35, 2, 0] + a.arg + a.arg2)
    }
}
