@testable import Loom3DPhysics
import XCTest

final class HullFacePointTests: XCTestCase {
    private func corners() -> [V3] {
        var out: [V3] = []
        for x: Float in [-1, 1] { for y: Float in [-1, 1] { for z: Float in [-1, 1] { out.append(V3(x, y, z)) } } }
        return out
    }

    func testPointsInsideAFaceDoNotNotchTheHull() throws {
        let inner: [[V3]] = [
            [V3(0, 1, 0)],
            [V3(0.3, -1, 0.2)],
            [V3(1, 0.5, 0.5)],
            [V3(0, 1, 0), V3(0.5, 1, 0.5), V3(-0.4, 1, 0.1), V3(0.3, -1, 0.2), V3(-1, 0, 0), V3(0.2, -0.6, 1)],
        ]
        for points in inner {
            for input in [points + corners(), corners() + points] {
                let hull = try XCTUnwrap(P3HullBuilder.hull(input))
                XCTAssertEqual(hull.verts.count, 8)
                XCTAssertEqual(hull.faces.map(\.count), [4, 4, 4, 4, 4, 4])
                XCTAssertEqual(hull.edges.count, 12)
                let mass = P3HullBuilder.mass(hull, density: 1)
                XCTAssertEqual(mass.mass, 8, accuracy: 1e-3)
                XCTAssertEqual(len3(mass.center), 0, accuracy: 1e-3)
            }
        }
    }

    func testAPointInsideATriangularFaceIsDropped() throws {
        let hull = try XCTUnwrap(P3HullBuilder.hull([V3(0.25, 0, 0.25), V3(0, 0, 0), V3(1, 0, 0), V3(0, 1, 0), V3(0, 0, 1)]))
        XCTAssertEqual(hull.verts.count, 4)
        XCTAssertEqual(hull.edges.count, 6)
        XCTAssertEqual(P3HullBuilder.mass(hull, density: 6).mass, 1, accuracy: 1e-3)
    }

    func testABoxRestsOnAHullWithAPointInsideItsTopFace() {
        var def = P3WorldDef()
        def.workers = 1
        let world = P3World(def)
        world.watchdog.enabled = false
        let ground = world.createBody(P3BodyDef(type: .static))
        world.addShape(ground, .hull(points: [V3(0, 1, 0)] + corners()))
        let box = world.createBody(P3BodyDef(type: .dynamic, position: V3(-0.6, 1.1, -0.2)))
        world.addShape(box, .box(halfExtents: V3(repeating: 0.1)))
        for _ in 0..<60 { world.step(1 / 60) }
        XCTAssertEqual(world.position(box).y, 1.1, accuracy: 0.02)
    }

    private func fall(_ points: [V3], from place: V3, on ground: V3 = V3(repeating: 0.5)) -> (world: P3World, body: Int32) {
        var def = P3WorldDef()
        def.workers = 1
        let world = P3World(def)
        world.watchdog.enabled = false
        world.addShape(world.createBody(P3BodyDef(type: .static)), .box(halfExtents: ground))
        let body = world.createBody(P3BodyDef(type: .dynamic, position: place))
        world.addShape(body, .hull(points: points))
        return (world, body)
    }

    func testAHullOverTheRimOfABoxTouchesIt() {
        let pastTheRim = [V3(0.2, 0, -0.3), V3(0.2, 0.2, -0.3), V3(-0.1, 0, -0.1), V3(-0.1, -0.1, 0.3)]
        let onTheTop = [V3(0.1, 0.2, 0.2), V3(-0.1, 0.2, 0.3), V3(-0.3, -0.1, -0.2), V3(-0.1, 0, 0.1)]
        for (points, place) in [(pastTheRim, V3(0.5, 0.5, -0.5)), (onTheTop, V3(0.4, 0.5, -0.2))] {
            let (world, body) = fall(points, from: place)
            world.step(1 / 60)
            XCTAssertEqual(world.touchingContactCount, 1, "\(place)")
            XCTAssertGreaterThan(world.position(body).y, place.y, "\(place)")
        }
    }

    func testAContactWithAFloorHoldsTheLowestCorner() {
        var random = P3Scenes.Random(7), scratch = P3Scratch()
        func vector() -> V3 { V3(random.range(-1, 1), random.range(-1, 1), random.range(-1, 1)) }
        for start in 0..<400 {
            let world = P3World()
            world.addShape(world.createBody(P3BodyDef(type: .static)), .box(halfExtents: V3(20, 0.5, 20)))
            let points = (0..<6).map { _ in vector() * 0.4 }, turn = Quat(angle: random.range(-3, 3), axis: norm3(vector()))
            guard world.addShape(world.createBody(P3BodyDef(type: .dynamic)), .hull(points: points)) >= 0 else { continue }
            let low = points.map { turn.act($0).y }.min()!
            var cache = P3SatCache()
            for _ in 0..<2 {
                let contact = P3Collide.polys(world.polys[0], world.polys[1], world.geometryRows, P3Transform(p: V3(0, 0.4 - low, 0), q: turn), &scratch, &cache)
                XCTAssertEqual(contact.lowest, -0.1, accuracy: p3LinearSlop + 1e-4, "start \(start)")
            }
        }
    }

    func testAHullLiesStillOnAFloor() {
        var random = P3Scenes.Random(5)
        for corners in [8, 16] {
            for start in 0..<20 {
                let points = (0..<corners).map { _ in norm3(V3(random.range(-1, 1), random.range(-1, 1), random.range(-1, 1))) * 0.3 }
                let (world, body) = fall(points, from: V3(0, 0.9, 0), on: V3(20, 0.5, 20))
                for _ in 0..<600 { world.step(1 / 60) }
                XCTAssertFalse(world.isAwake(body), "\(corners) corners, start \(start)")
                XCTAssertGreaterThan(points.map { world.position(body).y + world.rotation(body).act($0).y }.min()!, 0.49, "\(corners) corners, start \(start)")
            }
        }
    }
}
