import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class NativeSoftTransitionTests: LoomUITestCase {
    static let behaviors = [
        "1. nativeSoftGrow@1.15/0.3 grows a hosted view from 1.15 on the TGUIKit soft spring (mass 3, stiffness 1000, damping 500, 0.5 s stretched to 0.3 s) with a 0.2 s fade-in",
        "2. nativeSoftGrow without a scale starts from 0.1",
        "3. shrink@0.75/0.2/easeOut leaves a hosted view with a 0.2 s fade and scale to 0.75 and removes it afterwards",
        "4. nativeSoftShrink leaves a hosted view on the soft spring with the 0.2 s fade",
        "5. springGrow and grow keep their own animations",
        "6. softGrow and softShrink on a hosted view keep their old behaviour: no appear animation and a plain fade out",
    ]

    private var made: [String: EmptyControl] = [:]

    private func view(_ transition: String) throws -> LoomView {
        let view = try loomView("""
        state open = false
        ZStack(alignment: .topLeading) {
            if open {
                Media("page").frame(width: 120, height: 80).transition("\(transition)").id("page")
            }
        }.frame(width: 300, height: 300)
        """, width: 300, height: 300)
        view.media = { [unowned self] e, _ in
            let m = EmptyControl(layerBacked: true)
            self.made[e.style.image] = m
            return m
        }
        keepWindow(view, deferred: true)
        view.updateNow()
        return view
    }

    private func scale(_ value: Any?) throws -> CGFloat {
        let transform = try XCTUnwrap((value as? NSValue)?.caTransform3DValue)
        return transform.m11
    }

    func testSoftGrowStartsFromTheScaleOnTheSoftSpring() throws {
        let view = try view("nativeSoftGrow@1.15/0.3|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let spring = try XCTUnwrap(layer.animation(forKey: "loom.appear") as? CASpringAnimation, Self.behaviors[0])
        XCTAssertEqual(spring.keyPath, "transform", Self.behaviors[0])
        XCTAssertEqual(spring.mass, 3, Self.behaviors[0])
        XCTAssertEqual(spring.stiffness, 1000, Self.behaviors[0])
        XCTAssertEqual(spring.damping, 500, Self.behaviors[0])
        XCTAssertEqual(spring.duration, 0.5, Self.behaviors[0])
        XCTAssertEqual(spring.speed, Float(0.5 / 0.3), accuracy: 0.0001, Self.behaviors[0])
        XCTAssertEqual(try scale(spring.fromValue), 1.15, accuracy: 0.0001, Self.behaviors[0])
        XCTAssertEqual(try scale(spring.toValue), 1, accuracy: 0.0001, Self.behaviors[0])
        let fade = try XCTUnwrap(layer.animation(forKey: "loom.appearOpacity") as? CABasicAnimation, Self.behaviors[0])
        XCTAssertEqual(fade.fromValue as? Float, 0, Self.behaviors[0])
        XCTAssertEqual(fade.duration, 0.2, accuracy: 0.0001, Self.behaviors[0])
    }

    func testSoftGrowDefaultsToTenPercent() throws {
        let view = try view("nativeSoftGrow|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let spring = try XCTUnwrap(layer.animation(forKey: "loom.appear") as? CASpringAnimation, Self.behaviors[1])
        XCTAssertEqual(try scale(spring.fromValue), 0.1, accuracy: 0.0001, Self.behaviors[1])
    }

    func testShrinkLeavesWithTheBetaFadeAndScale() throws {
        let view = try view("nativeSoftGrow@1.15/0.3|shrink@0.75/0.2/easeOut")
        open(view)
        let page = try XCTUnwrap(made["page"])
        close(view)
        XCTAssertTrue(page.view.superview === view, Self.behaviors[2])
        let layer = try XCTUnwrap(page.view.layer)
        let fade = try XCTUnwrap(layer.animation(forKey: "loom.retire") as? CABasicAnimation, Self.behaviors[2])
        XCTAssertEqual(fade.toValue as? Float, 0, Self.behaviors[2])
        XCTAssertEqual(fade.duration, 0.2, accuracy: 0.0001, Self.behaviors[2])
        let shrink = try XCTUnwrap(layer.animation(forKey: "loom.retireScale") as? CABasicAnimation, Self.behaviors[2])
        XCTAssertEqual(try scale(shrink.toValue), 0.75, accuracy: 0.0001, Self.behaviors[2])
        XCTAssertEqual(shrink.duration, 0.2, accuracy: 0.0001, Self.behaviors[2])
        let deadline = Date().addingTimeInterval(5)
        while page.view.superview != nil && Date() < deadline {
            RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.01))
        }
        XCTAssertNil(page.view.superview, Self.behaviors[2])
        XCTAssertNil(layer.animation(forKey: "loom.retire"), Self.behaviors[2])
        XCTAssertNil(layer.animation(forKey: "loom.retireScale"), Self.behaviors[2])
    }

    func testSoftShrinkLeavesOnTheSoftSpring() throws {
        let view = try view("|nativeSoftShrink@0.75/0.3")
        open(view)
        let page = try XCTUnwrap(made["page"])
        close(view)
        let layer = try XCTUnwrap(page.view.layer)
        let fade = try XCTUnwrap(layer.animation(forKey: "loom.retire") as? CABasicAnimation, Self.behaviors[3])
        XCTAssertEqual(fade.toValue as? Float, 0, Self.behaviors[3])
        XCTAssertEqual(fade.duration, 0.2, accuracy: 0.0001, Self.behaviors[3])
        let spring = try XCTUnwrap(layer.animation(forKey: "loom.retireScale") as? CASpringAnimation, Self.behaviors[3])
        XCTAssertEqual(spring.mass, 3, Self.behaviors[3])
        XCTAssertEqual(spring.stiffness, 1000, Self.behaviors[3])
        XCTAssertEqual(spring.damping, 500, Self.behaviors[3])
        XCTAssertEqual(spring.speed, Float(0.5 / 0.3), accuracy: 0.0001, Self.behaviors[3])
        XCTAssertEqual(try scale(spring.toValue), 0.75, accuracy: 0.0001, Self.behaviors[3])
    }

    func testSpringGrowKeepsItsSpring() throws {
        let view = try view("springGrow@1.15/0.3|")
        open(view)
        let layer = try XCTUnwrap(made["page"]?.view.layer)
        let spring = try XCTUnwrap(layer.animation(forKey: "loom.appear") as? CASpringAnimation, Self.behaviors[4])
        XCTAssertEqual(spring.mass, 5, Self.behaviors[4])
        XCTAssertEqual(spring.stiffness, 900, Self.behaviors[4])
        XCTAssertEqual(spring.damping, 88, Self.behaviors[4])
    }

    func testPlainSoftGrowStaysANoOpForHostedViews() throws {
        let view = try view("softGrow@1.15/0.3|softShrink@0.75/0.3")
        open(view)
        let page = try XCTUnwrap(made["page"])
        let layer = try XCTUnwrap(page.view.layer)
        XCTAssertNil(layer.animation(forKey: "loom.appear"), Self.behaviors[5])
        XCTAssertNil(layer.animation(forKey: "loom.appearOpacity"), Self.behaviors[5])
        close(view)
        XCTAssertNotNil(layer.animation(forKey: "loom.retire") as? CABasicAnimation, Self.behaviors[5])
        XCTAssertNil(layer.animation(forKey: "loom.retireScale"), Self.behaviors[5])
    }

    private func played(_ key: String, _ layer: CALayer) throws -> String? {
        guard let animation = layer.animation(forKey: key) as? CABasicAnimation else { return nil }
        let seconds = String(format: "%.2f", animation.duration / Double(animation.speed))
        var value = ""
        if animation.keyPath == "transform" { value = String(format: "%.2f ", try scale(key == "loom.appear" ? animation.fromValue : animation.toValue)) }
        if animation.keyPath == "position", let point = (key == "loom.appear" ? animation.fromValue : animation.toValue) as? NSValue {
            value = "\(Int(point.pointValue.x)),\(Int(point.pointValue.y)) "
        }
        if let spring = animation as? CASpringAnimation { return "\(value)\(seconds) spring \(Int(spring.mass)) \(Int(spring.stiffness)) \(Int(spring.damping))" }
        let named: [(String, CAMediaTimingFunctionName)] = [("linear", .linear), ("easeIn", .easeIn), ("easeOut", .easeOut), ("easeInOut", .easeInEaseOut)]
        return "\(value)\(seconds) " + (named.first { animation.timingFunction == CAMediaTimingFunction(name: $0.1) }?.0 ?? "none")
    }

    func testAHostedViewPlaysTheTimesOfItsOwnSides() throws {
        let easeIn = ".animation(duration: 0.35, curve: \"easeIn\")", spring = ".animation(spring: 0.4, bounce: 0, delay: 0.1, duration: 0.45)"
        let cases: [(transition: String, animation: String, enters: [String?], leaves: [String?]?)] = [
            ("none|none", "", [nil, nil], [nil, nil, "0.20 easeInOut"]),
            ("none|none", easeIn, [nil, nil], [nil, nil, "0.35 easeIn"]),
            ("fade|", "", [nil, "0.20 easeInOut"], nil),
            ("fade|", easeIn, [nil, "0.35 easeIn"], nil),
            ("fade|fade", spring, [nil, "0.45 easeInOut"], [nil, nil, "0.45 easeInOut"]),
            ("opacity/0.4|fade/0.3", easeIn, [nil, "0.40 easeInOut"], [nil, nil, "0.30 easeInOut"]),
            ("fade/0.4/spring|fade/0.4/spring", "", [nil, "0.40 easeInOut"], [nil, nil, "0.40 easeInOut"]),
            ("fade//spring|shrink@0.5//spring", easeIn, [nil, "0.35 easeIn"], [nil, "0.50 0.35 easeIn", "0.35 easeIn"]),
            ("springGrow/0.4/spring|springShrink/0.4/spring", "", ["0.20 0.40 spring 5 900 88", "0.40 easeInOut"], [nil, "0.20 0.40 spring 5 900 88", "0.40 easeInOut"]),
            ("softGrow|softShrink", easeIn, [nil, nil], [nil, nil, "0.30 easeIn"]),
            ("shrink|softGrow", "", [nil, nil], [nil, nil, "0.30 easeInOut"]),
            ("pop|nativeSoftGrow@0.5", "", [nil, nil], [nil, nil, "0.30 easeInOut"]),
            ("grow@300/0.4/linear|shrink@-2/0.4/linear", "", ["100.00 0.40 linear", "0.40 linear"], [nil, "0.00 0.40 linear", "0.40 linear"]),
            ("slideRight|slideBottomFade", "", ["50,0 0.20 easeInOut", nil], ["0,20 0.20 easeInOut", nil, "0.20 easeInOut"]),
            ("slideTopFade@9/0.4/spring|slideLeft@7/0.4/spring", "", ["0,-9 0.40 spring 3 1000 500", "0.40 easeOut"], ["-7,0 0.40 spring 3 1000 500", nil, nil]),
        ]
        for list in ["", "ScrollView { List(spacing: 0) { for row in [1, 2] key row { Text(\"row\") } } }.frame(width: 300, height: 100)"] {
            for (transition, animation, enters, leaves) in cases {
                let hosted = NSView(frame: NSRect(x: 0, y: 0, width: 50, height: 20)), name = "\(transition) \(animation) \(list)"
                hosted.wantsLayer = true
                let view = try loomView("""
                state open = false
                ZStack(alignment: .topLeading) {
                    \(list)
                    if open { Media("page").frame(width: 120, height: 80).transition("\(transition)")\(animation) }
                }.frame(width: 300, height: 300)
                """, width: 300, height: 300)
                view.media = { _, _ in LoomHostedControl(hosted, keepsSize: true) }
                keepWindow(view, deferred: true)
                view.updateNow()
                open(view)
                let layer = try XCTUnwrap(hosted.layer)
                XCTAssertEqual(try ["loom.appear", "loom.appearOpacity"].map { try played($0, layer) }, enters, name)
                close(view)
                XCTAssertEqual(hosted.superview === view, leaves != nil, name)
                XCTAssertEqual(try ["loom.retireSlide", "loom.retireScale", "loom.retire"].map { try played($0, layer) }, leaves ?? [nil, nil, nil], name)
            }
        }
    }

    private final class Moved: NSView {
        var moves: [String] = []

        override func animator() -> Self {
            let context = NSAnimationContext.current, points = (1 ... 2).map { index in
                var point: [Float] = [0, 0]
                context.timingFunction?.getControlPoint(at: index, values: &point)
                return point.map { String(format: "%.2f", $0) }.joined(separator: " ")
            }
            moves.append(String(format: "%.0f %.2f ", frame.minX, context.duration) + points.joined(separator: " "))
            return self
        }
    }

    func testAHostedViewMovesOnTheTimesOfItsOwnAnimation() throws {
        let easeInOut = "0.42 0.00 0.58 1.00"
        let cases = [
            ("", "0 0.20 \(easeInOut)", nil),
            (".animation(0.35)", "0 0.35 \(easeInOut)", "0 0.35 \(easeInOut)"),
            (".animation(duration: 0.35, curve: \"easeIn\")", "0 0.35 0.42 0.00 1.00 1.00", "0 0.35 0.42 0.00 1.00 1.00"),
            (".animation(duration: 0.35, curve: [0.1, 0.2, 0.3, 0.4])", "0 0.35 0.10 0.20 0.30 0.40", "0 0.35 0.10 0.20 0.30 0.40"),
            (".animation(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5, duration: 0.45)", "0 0.45 \(easeInOut)", "0 0.45 spring 3 1000 500"),
        ] as [(String, String, String?)]
        for followsCurve in [false, true] {
            for (animation, plain, curved) in cases {
                let hosted = Moved(frame: NSRect(x: 0, y: 0, width: 50, height: 20))
                hosted.wantsLayer = true
                let view = try loomView("""
                state left = 0
                ZStack(alignment: .topLeading) {
                    Media("page").frame(width: 50, height: 20).transition("fade|fade")\(animation).margin(leading: left)
                }.frame(width: 300, height: 300, alignment: .topLeading)
                """, width: 300, height: 300)
                view.nativeMovesFollowCurve = followsCurve
                view.media = { _, _ in LoomHostedControl(hosted, keepsSize: true) }
                keepWindow(view, deferred: true)
                view.updateNow()
                hosted.moves = []
                view.runtime.set("left", .int(40)); view.updateNow()
                XCTAssertEqual(hosted.frame.minX, 40, animation)
                if let spring = hosted.layer?.animation(forKey: "position") as? CASpringAnimation {
                    let start = try XCTUnwrap(spring.fromValue as? NSValue).pointValue.x - (hosted.layer?.anchorPoint.x ?? 0) * 50
                    hosted.moves.append(String(format: "%.0f %.2f spring %.0f %.0f %.0f", start, spring.duration / Double(spring.speed), spring.mass, spring.stiffness, spring.damping))
                }
                XCTAssertEqual(hosted.moves, (followsCurve ? curved : plain).map { [$0] } ?? [], "\(animation) \(followsCurve)")
            }
        }
    }
}
