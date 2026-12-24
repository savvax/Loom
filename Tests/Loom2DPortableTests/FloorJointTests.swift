import XCTest
@testable import Loom2D

final class FloorJointTests: XCTestCase {
    private let shapes: [(String, P2Geometry, Float)] = [
        ("box", .box(0.2, 0.2), 0.1),
        ("capsule", .capsule(V2(-0.2, 0), V2(0.2, 0), radius: 0.05), 0.05),
        ("hull", .polygon([V2(-0.15, -0.1), V2(0.2, -0.1), V2(0, 0.2)], radius: 0), 0.1),
        ("rod", .box(1, 0.02), 0.01),
    ]

    @discardableResult private func block(_ world: P2World, from lower: V2, to upper: V2) -> Int32 {
        let body = world.createBody(P2BodyDef(type: .static, position: (lower + upper) / 2))
        world.addShape(body, .box(upper.x - lower.x, upper.y - lower.y))
        return body
    }

    private func slide(_ shape: P2Geometry, height: Float, speed: Float, _ floor: (P2World) -> Void) -> V2 {
        let world = P2World()
        floor(world)
        let body = world.createBody(P2BodyDef(type: .dynamic, position: V2(0, height)))
        world.addShape(body, shape)
        for _ in 0..<30 { world.step(1 / 60) }
        world.setLinearVelocity(body, V2(speed, 0))
        for _ in 0..<60 { world.step(1 / 60) }
        return world.position(body)
    }

    func testBodiesSlideOverJointsAsOnOneFloor() {
        for (name, shape, height) in shapes {
            for speed: Float in [3, 10] {
                let one = slide(shape, height: height, speed: speed) { block($0, from: V2(-5, -1), to: V2(20, 0)) }
                let many = slide(shape, height: height, speed: speed) { for i in -5..<20 { block($0, from: V2(Float(i), -1), to: V2(Float(i + 1), 0)) } }
                XCTAssertEqual(many.x, one.x, accuracy: 0.02 * one.x, "\(name) at \(speed) m/s")
                XCTAssertEqual(many.y, one.y, accuracy: 0.002, "\(name) at \(speed) m/s")
            }
        }
    }

    func testAStepOfOneCentimetreStillStopsABox() {
        let end = slide(.box(0.2, 0.2), height: 0.1, speed: 2) {
            block($0, from: V2(-5, -1), to: V2(0.3, 0))
            block($0, from: V2(0.3, -1), to: V2(5, 0.01))
        }
        XCTAssertLessThan(end.x, 0.21)
    }

    func testAWallBehindAJointStillStopsEveryShape() {
        for (name, shape, height) in shapes {
            for gap: Float in [0, 0.001, 0.01] {
                let end = slide(shape, height: height, speed: 10) {
                    block($0, from: V2(-5, -1), to: V2(1, 0))
                    block($0, from: V2(1, -1), to: V2(5, 0))
                    block($0, from: V2(1 + gap, 0), to: V2(1.1 + gap, 5))
                }
                XCTAssertLessThan(end.x, 1 + gap, "\(name), wall \(gap) behind the joint")
            }
        }
    }

    private struct Pile {
        let world = P2World()
        var floor: [Int32] = [], planks: [Int32] = [], reported: [SIMD2<Int32>: Int] = [:]

        init(start: Int) {
            for i in -10..<10 { floor.append(world.createBody(P2BodyDef(type: .static, position: V2((Float(i) + 0.5) * 0.32, -0.5)))) }
            for tile in floor { world.addShape(tile, .box(0.32, 1)) }
            for i in 0..<4 {
                let body = world.createBody(P2BodyDef(type: .dynamic, position: V2(Float((start * 7 + i * 5) % 13) * 0.05 - 0.3, 0.4 + Float(i) * 0.5), angle: Float((start * 5 + i * 3) % 11) * 0.28))
                world.addShape(body, .box(0.6, 0.06))
                planks.append(body)
            }
            for _ in 0..<900 {
                world.step(1 / 60)
                for event in world.contactBeginEvents { reported[SIMD2(event.bodyA, event.bodyB), default: 0] += 1 }
                for event in world.contactEndEvents { reported[SIMD2(event.bodyA, event.bodyB), default: 0] -= 1 }
            }
        }

        func liesOn(_ tile: Int32) -> [Int32] {
            planks.filter { plank in
                let pose = world.transform(plank), corners = [V2(-0.3, -0.03), V2(0.3, -0.03), V2(0.3, 0.03), V2(-0.3, 0.03)].map { pose.apply($0) }
                let down = corners.filter { $0.y < 0.001 }.map(\.x), middle = world.position(tile).x
                return down.count == 2 && min(down.max()!, middle + 0.16) - max(down.min()!, middle - 0.16) > 0.01
            }
        }
    }

    func testAPlankAtRestHasReportedEveryFloorBoxItLiesOn() {
        for start in 0..<10 {
            let pile = Pile(start: start)
            for tile in pile.floor {
                for plank in pile.liesOn(tile) {
                    XCTAssertEqual(pile.reported[SIMD2(tile, plank), default: 0] + pile.reported[SIMD2(plank, tile), default: 0], 1, "start \(start)")
                }
            }
        }
    }

    func testAPlankWakesWhenAFloorBoxItLiesOnIsRemoved() {
        for start in 0..<10 {
            let pile = Pile(start: start)
            for tile in pile.floor {
                let planks = pile.liesOn(tile)
                pile.world.destroyBody(tile)
                for plank in planks { XCTAssertTrue(pile.world.isAwake(plank), "start \(start)") }
            }
        }
    }

    func testOnlyALandingReportsASpeedAtTheJoints() {
        for (name, shape) in shapes.map({ ($0.0, $0.1) }) + [("ball", P2Geometry.circle(0.1))] {
            let world = P2World()
            for i in -10..<30 { block(world, from: V2(Float(i) * 0.32, -1), to: V2(Float(i + 1) * 0.32, 0)) }
            let body = world.createBody(P2BodyDef(type: .dynamic, position: V2(0, 0.7)))
            world.addShape(body, shape)
            func fastest(_ steps: Int) -> Float {
                var speed: Float = 0
                for _ in 0..<steps {
                    world.step(1 / 60)
                    speed = world.contactBeginEvents.reduce(speed) { max($0, $1.speed) }
                }
                return speed
            }
            XCTAssertGreaterThan(fastest(60), 3, name)
            world.setLinearVelocity(body, V2(3, 0))
            XCTAssertLessThan(fastest(90), 0.5, name)
        }
    }

    func testARodThrownUpFromBelowDoesNotPassThroughTheNextFloorBox() {
        for start in 0..<40 {
            let world = P2World(), gap = 0.1 + Float(start % 5) * 0.05, turn = 0.35 + Float(start / 5) * 0.05
            block(world, from: V2(-2, -0.05), to: .zero)
            block(world, from: V2(gap, -0.05), to: V2(gap + 2, 0))
            let along = V2(cos(turn), -sin(turn)), up = V2(sin(turn), cos(turn))
            let body = world.createBody(P2BodyDef(type: .dynamic, position: along * 0.1 + up * 0.012, angle: -turn))
            world.addShape(body, .box(1, 0.02))
            world.setLinearVelocity(body, V2(0, 20))
            for _ in 0..<3 { world.step(1 / 60) }
            let pose = world.transform(body), right = pose.p + V2(pose.q.x, pose.q.y) * 0.5, left = pose.p - V2(pose.q.x, pose.q.y) * 0.5
            XCTAssertFalse(min(left.y, right.y) > 0 && max(left.x, right.x) > gap + 0.05, "gap \(gap), turned by \(turn)")
        }
    }

    func testABoxThatLandsOnTheJointOfTwoOneWayPlatformsStaysOnTop() {
        for start in 0..<100 {
            let world = P2World(P2WorldDef(gravity: V2(0, 10)))
            for i in -2..<2 {
                var platform = P2ShapeDef()
                platform.oneWay = true
                world.addShape(world.createBody(P2BodyDef(type: .static, position: V2(Float(i) + 0.5, 0.05))), .box(1, 0.1), platform)
            }
            let body = world.createBody(P2BodyDef(type: .dynamic, position: V2(Float(start % 10) * 0.02 - 0.1, -0.5), angle: Float(start / 10) * 0.15))
            world.addShape(body, .box(0.2, 0.2))
            for _ in 0..<120 { world.step(1 / 60) }
            XCTAssertEqual(world.position(body).y, -0.1, accuracy: 0.01, "start \(start)")
        }
    }
}
