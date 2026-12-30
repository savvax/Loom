import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

private struct ReferenceFlight {
    let transform: CATransform3D
    let center: CGPoint
    let alpha: CGFloat
    let maskEdge: CGFloat?

    static func smooth(_ value: CGFloat) -> CGFloat {
        let value = max(0, min(1, value))
        return value * value * (3 - 2 * value)
    }

    static func frame(progress: CGFloat, dismissing: Bool, source: CGRect, card: CGRect) -> ReferenceFlight {
        let p = max(0, min(1, progress))
        if p == 1 { return ReferenceFlight(transform: CATransform3DIdentity, center: CGPoint(x: card.midX, y: card.midY), alpha: 1, maskEdge: nil) }
        let impact: CGFloat = dismissing ? 1 : 0.5
        let tail = 1 - smooth((p - 0.88) / 0.12)
        func flight(_ time: CGFloat, start: CGFloat, arrival: CGFloat, hold: CGFloat = 0) -> CGFloat {
            let arrival = dismissing ? 0 : arrival
            let hold = hold * impact
            if time < impact {
                let t = max(0, time - hold) / (impact - hold)
                return (t * t * t - 2 * t * t + t) * start + (-2 * t * t * t + 3 * t * t) + (t * t * t - t * t) * arrival
            }
            let elapsed = time - impact
            return 1 + arrival / ((impact - hold) * 14) * exp(-6 * elapsed) * sin(14 * elapsed) * tail
        }
        let halfWidth = card.width * 0.5
        let halfHeight = card.height * 0.5
        let corners = [CGPoint(x: -halfWidth, y: -halfHeight), CGPoint(x: halfWidth, y: -halfHeight), CGPoint(x: halfWidth, y: halfHeight), CGPoint(x: -halfWidth, y: halfHeight)]
        let camera = max(280, card.width * 1.2)
        func pose(pitch: CGFloat, yaw: CGFloat, roll: CGFloat, scale: CGFloat) -> CATransform3D {
            var transform = CATransform3DIdentity
            transform.m34 = -tail / camera
            transform = CATransform3DRotate(transform, pitch, 1, 0, 0)
            transform = CATransform3DRotate(transform, yaw, 0, 1, 0)
            transform = CATransform3DRotate(transform, roll, 0, 0, 1)
            return CATransform3DScale(transform, scale, scale, 1)
        }
        func project(_ transform: CATransform3D) -> [CGPoint] {
            corners.map { point in
                let w = max(0.001, point.x * transform.m14 + point.y * transform.m24 + transform.m44)
                return CGPoint(x: (point.x * transform.m11 + point.y * transform.m21) / w, y: (point.x * transform.m12 + point.y * transform.m22) / w)
            }
        }
        let slotPitch: CGFloat = 50 * .pi / 180
        let slotScale = min(1, source.width / max(1, card.height))
        let slotReach = project(pose(pitch: slotPitch, yaw: 0, roll: -.pi / 2, scale: slotScale)).map { abs($0.x) }.max() ?? halfHeight
        let startScale = slotScale * min(1, source.width * 0.45 / max(1, slotReach))
        let slotLine = source.midY
        let sidewaysHold: CGFloat = card.minY < slotLine && !dismissing ? 0.6 : 0.45
        func cardPose(_ time: CGFloat) -> (transform: CATransform3D, travel: CGFloat, sideTravel: CGFloat, velocity: CGFloat) {
            let travel = flight(time, start: 1.2, arrival: 0.16, hold: 0.1)
            let twist = smooth((time / impact - sidewaysHold + 0.05) / 0.3)
            let velocity = (flight(time + 0.004, start: 1.2, arrival: 0.16, hold: 0.1) - flight(time - 0.004, start: 1.2, arrival: 0.16, hold: 0.1)) / 0.008 * impact / 1.5 * twist
            return (pose(pitch: slotPitch * (1 - flight(time, start: 0, arrival: 0.16, hold: 0.38)), yaw: velocity * 9 * .pi / 180,
                         roll: -(1 - flight(time, start: 0, arrival: 0.18, hold: 0.4)) * .pi / 2,
                         scale: startScale + (1 - startScale) * flight(time, start: 0, arrival: 0.13, hold: 0.4)),
                    travel, flight(time, start: 0, arrival: 0.16, hold: sidewaysHold), velocity)
        }
        func baseCenterY(_ projected: [CGPoint], travel: CGFloat) -> CGFloat {
            let start = slotLine - (projected.map { $0.y }.max() ?? halfHeight)
            return start + (card.midY - start) * travel
        }
        let peak: CGFloat = dismissing ? 0.42 : 0.6 * impact
        let peakPose = cardPose(peak)
        let peakProjected = project(peakPose.transform)
        let clearance = max(0, slotLine + 4 - (baseCenterY(peakProjected, travel: peakPose.travel) + (peakProjected.map { $0.y }.min() ?? -halfHeight)))
        let current = cardPose(p)
        let peakTravel = max(0.001, peakPose.travel)
        let dip: CGFloat
        if p < peak {
            dip = current.travel / peakTravel
        } else {
            let fallSpan = dismissing ? 1 - peak : 0.8 * impact
            let peakSlope = (cardPose(peak + 0.004).travel - cardPose(peak - 0.004).travel) / 0.008 / peakTravel
            let t = min(1, (p - peak) / fallSpan)
            dip = (2 * t * t * t - 3 * t * t + 1) + (t * t * t - 2 * t * t + t) * peakSlope * fallSpan
        }
        let center = CGPoint(x: source.midX + (card.midX - source.midX) * current.sideTravel + card.width * 0.055 * current.velocity,
                             y: baseCenterY(project(current.transform), travel: current.travel) + clearance * dip)
        let clipped = p < (clearance > 0 ? peak : (dismissing ? 0.75 : impact))
        return ReferenceFlight(transform: current.transform, center: center, alpha: smooth(p / 0.045), maskEdge: clipped ? halfHeight + slotLine - center.y : nil)
    }
}

final class KeyframeGeometryTests: LoomUITestCase {
    static let flight = try! fixture("keyframe-card-flight")

    private func makeView(_ source: String, native: Bool = false) throws -> LoomView {
        let view = try loomView(source, width: 400, height: 400, trust: .app)
        if native { view.media = { _, _ in EmptyControl(followsMotion: true) } }
        return shown(view)
    }

    private func numbers(_ v: Value?) -> [CGFloat] { (v?.asList ?? []).map { CGFloat($0.asDouble ?? .nan) } }

    func testMatrixAndMaskRectFramesParseAndBadFramesAreDropped() {
        let k = LoomKeyframes.parse(.record([
            "matrix": .list([.list((0..<16).map { .double($0 % 5 == 0 ? 1 : 0) }), .list([1, 0, 0, 1, 5, 0].map { .double($0) }), .list([.double(1)])]),
            "maskRect": .list([.list([0, 0, 10, 10].map { .double($0) }), .list([0, 5, 10, 10].map { .double($0) })]),
            "duration": .double(1),
        ]))
        XCTAssertEqual(k?.lists["matrix"]?.count, 2)
        XCTAssertEqual(k?.lists["maskRect"]?.count, 2)
    }

    private func chain(_ id: String, in view: LoomView) -> [CALayer] {
        view.rustPage?.layers(id: id).first.map { Array(sequence(first: $0, next: \.superlayer)) } ?? []
    }

    private func inside(_ layer: CALayer) -> [CALayer] { (layer.sublayers ?? []).flatMap { [$0] + inside($0) } }

    private func corners(of layer: CALayer, _ rect: CGRect? = nil, in view: LoomView) -> [CGPoint] {
        let b = rect ?? layer.bounds
        return [CGPoint(x: b.minX, y: b.minY), CGPoint(x: b.maxX, y: b.minY), CGPoint(x: b.minX, y: b.maxY), CGPoint(x: b.maxX, y: b.maxY)].map { view.layer!.convert($0, from: layer) }
    }

    private func moment<T>(_ progress: Double, of layers: [CALayer], _ body: () throws -> T) throws -> T {
        LoomLayerTransaction.begin(animated: false)
        defer { LoomLayerTransaction.commit() }
        let kept = layers.map { ($0, $0.transform, $0.position, $0.bounds) }
        defer { for (layer, transform, position, bounds) in kept { (layer.transform, layer.position, layer.bounds) = (transform, position, bounds) } }
        for layer in layers {
            for a in (layer.animationKeys() ?? []).compactMap({ layer.animation(forKey: $0) as? CAKeyframeAnimation }) {
                guard let path = a.keyPath, ["transform", "position", "bounds"].contains(path), let times = a.keyTimes?.map(\.doubleValue), let values = a.values as? [NSValue] else { continue }
                let next = max(1, try XCTUnwrap(times.firstIndex { $0 >= progress })), by = CGFloat((progress - times[next - 1]) / (times[next] - times[next - 1]))
                func mixed<V>(_ value: (NSValue) -> V) -> V {
                    var (a, b) = (value(values[next - 1]), value(values[next]))
                    withUnsafeMutableBytes(of: &a) { a in withUnsafeBytes(of: &b) { b in
                        let (a, b) = (a.bindMemory(to: CGFloat.self), b.bindMemory(to: CGFloat.self))
                        for i in a.indices { a[i] += (b[i] - a[i]) * by }
                    } }
                    return a
                }
                switch path {
                case "transform": layer.transform = mixed(\.caTransform3DValue)
                case "position": layer.position = mixed(\.pointValue)
                default: layer.bounds = mixed(\.rectValue)
                }
            }
        }
        return try body()
    }

    func testMatrixKeyframesRunOnTheLayerWithTheirOffsetFoldedAfterTheProjection() throws {
        let view = try makeView("""
        state go = false
        Rect().fill(.accent).frame(width: 100, height: 60)
            .keyframes(matrix: go ? [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -0.002, 0, 0, 0, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]] : [], x: go ? [20, 0] : [], y: go ? [10, 0] : [], duration: 0.5).id("card")
        """)
        view.runtime.set("go", .bool(true))
        view.updateNow()
        let layer = try XCTUnwrap(chain("card", in: view).first { $0.animation(forKey: "loom.kf.matrix") != nil })
        let a = try XCTUnwrap(layer.animation(forKey: "loom.kf.matrix") as? CAKeyframeAnimation)
        XCTAssertEqual(a.keyPath, "transform")
        let first = try XCTUnwrap((a.values?.first as? NSValue)?.caTransform3DValue)
        XCTAssertEqual(first.m41, 20, accuracy: 1e-9)
        XCTAssertEqual(first.m42, 10, accuracy: 1e-9)
        XCTAssertNil(layer.animation(forKey: "loom.kf.x"))
        XCTAssertNil(layer.animation(forKey: "loom.kf.y"))
        view.runtime.set("go", .bool(false))
        view.updateNow()
        XCTAssertNil(layer.animation(forKey: "loom.kf.matrix"))
    }

    func testMaskRectClipsWhatTheViewShowsAfterItsMatrix() throws {
        let view = try makeView("""
        state go = false
        ZStack {
        Rect().fill(.accent).frame(width: 100, height: 60)
            .keyframes(matrix: go ? [[1, 0, 0, 0, 0, 0.7071, 0.7071, -0.0014, 0, -0.7071, 0.7071, 0, 0, 0, 0, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]] : [],
                       maskRect: go ? [[-1000, 30, 2000, 1000], [-1000, -1000, 2000, 2000]] : [], duration: 0.5).id("card")
        }.frame(width: 400, height: 400)
        """)
        view.runtime.set("go", .bool(true))
        view.updateNow()
        let layers = chain("card", in: view) + inside(try XCTUnwrap(view.rustPage?.layers(id: "card").first))
        let window = try XCTUnwrap(layers.first { $0.animation(forKey: "loom.clip.bounds") != nil })
        let card = view.unposedFrameInRoot(try XCTUnwrap(view.element(id: "card")))
        let shown = { try self.moment($0, of: layers) { self.corners(of: window, window.bounds.intersection(card.insetBy(dx: -100, dy: -100)), in: view) }.map { $0.y - card.minY } }
        let first = try shown(0)
        XCTAssertTrue(first.allSatisfy { $0 >= 30 - 1e-6 }, "\(first)")
        XCTAssertTrue(first.contains { abs($0 - 30) < 1e-6 })
        XCTAssertTrue(first.contains { $0 > 40 })
        XCTAssertEqual(try XCTUnwrap(shown(1).min()), -100, accuracy: 0.01)
        view.runtime.set("go", .bool(false))
        view.updateNow()
        XCTAssertNil(window.animation(forKey: "loom.clip.bounds"))
    }

    func testMatrixAndMaskKeyframesOnAMediaReachItsHostedView() throws {
        let view = try makeView("""
        state go = false
        VStack {
            Media("card").frame(width: 100, height: 60)
                .keyframes(matrix: go ? [[0.8, 0, 0, 0, 0, 0.6, 0.8, -0.002, 0, -0.8, 0.6, 0, 15, 25, 0, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]] : [],
                           maskRect: go ? [[-1000, 30, 2000, 1000], [-1000, -1000, 2000, 2000]] : [], duration: 0.5).id("card")
        }.frame(width: 400, height: 400)
        """, native: true)
        view.runtime.set("go", .bool(true))
        view.updateNow()
        let element = try XCTUnwrap(view.element(id: "card"))
        let native = try XCTUnwrap(view.nativeView(for: element)), layer = try XCTUnwrap(native.layer), mask = try XCTUnwrap(layer.mask)
        let drawn = chain("card", in: view), source = try XCTUnwrap(drawn.first)
        let mirror = try XCTUnwrap(layer.animation(forKey: "loom.slot.transform") as? CAKeyframeAnimation)
        let matrix = try XCTUnwrap(drawn.compactMap { $0.animation(forKey: "loom.kf.matrix") }.first)
        XCTAssertEqual([mirror.beginTime, mirror.duration], [matrix.beginTime, matrix.duration])
        let root = try XCTUnwrap(view.layer), card = view.unposedFrameInRoot(element)
        for progress in [0, 0.1, 0.35, 0.8, 1] {
            let (fromNative, fromSource) = try moment(progress, of: drawn + [layer]) { (corners(of: layer, in: view), corners(of: source, card, in: view)) }
            for (a, b) in zip(fromNative.sorted { ($0.y, $0.x) < ($1.y, $1.x) }, fromSource.sorted { ($0.y, $0.x) < ($1.y, $1.x) }) {
                XCTAssertEqual(a.x, b.x, accuracy: 0.01)
                XCTAssertEqual(a.y, b.y, accuracy: 0.01)
            }
        }
        let windows = try XCTUnwrap((mask.animation(forKey: "loom.slot.path") as? CAKeyframeAnimation)?.values)
        let times = try XCTUnwrap((mask.animation(forKey: "loom.slot.path") as? CAKeyframeAnimation)?.keyTimes).map(\.doubleValue)
        for index in 0..<3 {
            let edge = try moment(times[index], of: [layer]) {
                var points: [CGPoint] = []
                (windows[index] as! CGPath).applyWithBlock { element in
                    if element.pointee.type != .closeSubpath { points.append(root.convert(element.pointee.points[0], from: layer)) }
                }
                return points.map { $0.y - card.minY }.min()
            }
            XCTAssertEqual(try XCTUnwrap(edge), 30 - 1030 * times[index], accuracy: 0.01)
        }
        view.runtime.set("go", .bool(false))
        view.updateNow()
        XCTAssertNil(layer.animation(forKey: "loom.slot.transform"))
        XCTAssertNil(layer.mask)
    }

    func testTheDocumentFlightMatchesTheWalletPeerCardFlight() throws {
        let source = CGRect(x: 40, y: 330, width: 120, height: 36)
        let card = CGRect(x: 0, y: 0, width: 340, height: 200)
        for dismissing in [false, true] {
            let view = try makeView(Self.flight + """

            state frames = []
            on fly() { frames = wFlightFrames(\(dismissing ? 1 : 0), \(dismissing ? 0 : 1), \(dismissing), [\(source.minX), \(source.minY), \(source.width), \(source.height)], [0, 0, \(card.width), \(card.height)]) }
            Rect().frame(width: 10, height: 10)
            """)
            XCTAssertTrue(view.runtime.handle("fly", []))
            let frames = try XCTUnwrap(view.runtime.value(of: "frames")?.asList)
            XCTAssertEqual(frames.count, 121)
            for (index, frame) in frames.enumerated() {
                let p = CGFloat(dismissing ? 120 - index : index) / 120
                let reference = ReferenceFlight.frame(progress: p, dismissing: dismissing, source: source, card: card)
                guard case let .record(fields) = frame else { return XCTFail("frame \(index) is \(frame)") }
                let m = numbers(fields["matrix"])
                XCTAssertEqual(m.count, 16)
                let expected = CATransform3DConcat(reference.transform, CATransform3DMakeTranslation(reference.center.x - card.midX, reference.center.y - card.midY, 0))
                let got = try XCTUnwrap(LoomSurfaceValues.matrix(fields["matrix"]!))
                for corner in [CGPoint(x: -170, y: -100), CGPoint(x: 170, y: -100), CGPoint(x: 170, y: 100), CGPoint(x: -170, y: 100)] {
                    func project(_ t: CATransform3D) -> CGPoint {
                        let w = corner.x * t.m14 + corner.y * t.m24 + t.m44
                        return CGPoint(x: (corner.x * t.m11 + corner.y * t.m21 + t.m41) / w, y: (corner.x * t.m12 + corner.y * t.m22 + t.m42) / w)
                    }
                    let a = project(got), b = project(expected)
                    XCTAssertEqual(a.x, b.x, accuracy: 0.2, "p \(p) dismissing \(dismissing)")
                    XCTAssertEqual(a.y, b.y, accuracy: 0.2, "p \(p) dismissing \(dismissing)")
                }
                XCTAssertEqual(CGFloat(fields["alpha"]?.asDouble ?? -1), reference.alpha, accuracy: 0.002)
                let mask = numbers(fields["mask"])
                if let edge = reference.maskEdge {
                    XCTAssertEqual(mask[1], edge + reference.center.y - card.midY, accuracy: 0.2, "p \(p)")
                } else {
                    XCTAssertEqual(mask[1], -10000)
                }
            }
        }
    }
}
