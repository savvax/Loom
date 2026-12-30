import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

final class SharedTransitionRuleTests: LoomUITestCase {
    private func view(_ source: String, structural: Double = 0) throws -> LoomView {
        let view = try loomView(source, width: 200, height: 100)
        view.structuralAnimation = structural
        shown(view)
        CATransaction.flush()
        return view
    }

    private func box(_ modifiers: String, structural: Double = 0) throws -> LoomView {
        try view("""
        state shown = false
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 50, height: 50).fill(.red)
            if shown { Rect().frame(width: 40, height: 30).fill(.blue)\(modifiers).id("box") }
        }
        """, structural: structural)
    }

    private func show(_ view: LoomView, _ shown: Bool) {
        view.runtime.set("shown", .bool(shown))
        view.updateNow()
    }

    private func layer(_ view: LoomView, _ id: String = "box") throws -> LoomLayer {
        try XCTUnwrap(view.element(id: id)?.renderObject as? LoomLayer)
    }

    private func start(_ layer: CALayer, _ key: String = "retire") throws -> Double {
        try XCTUnwrap(try XCTUnwrap(layer.animation(forKey: key) as? CABasicAnimation).fromValue as? NSNumber).doubleValue
    }

    func testAViewWithoutAnExitThatLeavesWhileItFadesInFadesOnFromWhatIsShown() throws {
        let cases: [(name: String, modifiers: String, structural: Double)] = [
            ("the fade of the update", "", 8), ("a fade of its own", ".transition(\"fade\").animation(duration: 8, curve: \"linear\")", 0)
        ]
        for (name, modifiers, structural) in cases {
            let view = try box(modifiers, structural: structural)
            show(view, true)
            CATransaction.flush()
            let layer = try layer(view)
            XCTAssertLessThan(try XCTUnwrap(layer.presentation()).opacity, 0.5, name)
            show(view, false)
            XCTAssertLessThan(try start(layer), 0.5, name)
            XCTAssertEqual(layer.opacity, 0, name)
        }
    }

    private func cells(_ transition: String) throws -> LoomView {
        let view = try view("""
        state cells = [0]
        state filled = true
        ScrollView {
            LazyGrid(columns: 4, spacing: 0, cellHeight: 40) {
                for it in cells key it {
                    if filled { ZStack { Text("a").font(size: 20) }.fillWidth().fillHeight().transition("\(transition)").id("c\\(it)") }
                }
            }
        }
        """)
        view.structuralAnimation = 8
        view.runtime.set("cells", .list([.int(0), .int(1)]))
        view.updateNow()
        CATransaction.flush()
        return view
    }

    func testACellOfTextThatLeavesWhileItFadesInFadesOnFromWhatIsShown() throws {
        for (state, value) in [("cells", .list([])), ("filled", .bool(false))] as [(String, Value)] {
            let view = try cells("pop"), cells = try [layer(view, "c0"), layer(view, "c1")]
            XCTAssertLessThan(try XCTUnwrap(cells[1].presentation()).opacity, 0.5, state)
            view.runtime.set(state, value)
            view.updateNow()
            XCTAssertEqual(try start(cells[0]), 1, state)
            XCTAssertLessThan(try start(cells[1]), 0.5, state)
            XCTAssertEqual(cells.map { $0.animation(forKey: "retire")?.duration }, [8, 8], state)
        }
    }

    func testACellOfTextPlaysItsOwnExit() throws {
        for (transition, leaves) in [("pop", 8), ("pop|fade/0.6", 0.6), ("none", nil)] as [(String, Double?)] {
            let view = try cells(transition), cell = try layer(view, "c0")
            view.runtime.set("cells", .list([]))
            view.updateNow()
            XCTAssertEqual(cell.superlayer != nil, leaves != nil, transition)
            XCTAssertEqual(cell.animation(forKey: "retire")?.duration, leaves, transition)
        }
    }

    func testAViewAtRestFadesFromItsOwnOpacity() throws {
        for (modifiers, opacity, structural) in [("", 1, 0.3), (".opacity(0.6)", 0.6, 0.3), (".opacity(0.6).transition(\"fade\").animation(duration: 0.4, curve: \"linear\")", 0.6, 0)] as [(String, Double, Double)] {
            let view = try box(modifiers)
            show(view, true)
            let layer = try layer(view)
            layer.removeAllAnimations()
            CATransaction.flush()
            view.structuralAnimation = structural
            show(view, false)
            XCTAssertEqual(try start(layer), opacity, accuracy: 1e-6, modifiers)
            XCTAssertEqual(layer.animation(forKey: "retire")?.duration, structural > 0 ? structural : 0.4, modifiers)
        }
    }

    private func check(_ animation: CAAnimation?, _ curve: LoomCurve, _ name: String, line: UInt = #line) throws {
        let animation = try XCTUnwrap(animation, name, line: line)
        if case let .spring(mass, stiffness, damping, _) = curve.kind {
            let played = try XCTUnwrap(animation as? CASpringAnimation, name, line: line)
            XCTAssertEqual([played.mass, played.stiffness, played.damping], [mass, stiffness, damping], name, line: line)
            XCTAssertEqual(played.duration / Double(played.speed), curve.duration, accuracy: 1e-6, name, line: line)
        } else if case let .timing(timing) = curve.kind {
            XCTAssertFalse(animation is CASpringAnimation, name, line: line)
            XCTAssertEqual(animation.duration, curve.duration, name, line: line)
            XCTAssertEqual(animation.timingFunction, LoomCurve.timingFunction(.named(timing)), name, line: line)
        }
    }

    private func point(_ value: Any?) -> CGPoint? { (value as? NSValue)?.pointValue }

    private typealias Shift = (offset: CGPoint, curve: LoomCurve)
    private static let own = timed(0.7, "easeIn"), soft = LoomCurve(kind: .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5), duration: 0.4, delay: 0)
    private static func timed(_ seconds: Double, _ name: String) -> LoomCurve { LoomCurve(kind: .timing(name), duration: seconds, delay: 0) }

    private static let sides: [(name: String, enters: [Shift], fadeIn: LoomCurve?, leaves: Shift, fadeOut: LoomCurve?)] = [
        ("slideRight", [(CGPoint(x: 40, y: 0), own)], nil, (CGPoint(x: 40, y: 0), own), nil),
        ("slideLeftFade@30", [(CGPoint(x: -30, y: 0), own)], own, (CGPoint(x: -30, y: 0), own), own),
        ("slideTop/0.4/spring", [(CGPoint(x: 0, y: -30), soft)], nil, (CGPoint(x: 0, y: -30), soft), nil),
        ("slideBottomFade/0.4/spring", [(CGPoint(x: 0, y: 30), soft)], timed(0.4, "easeOut"), (CGPoint(x: 0, y: 30), soft), timed(0.4, "easeOut")),
        ("slideRightFade/0.3/easeIn+x5+y-7", [(CGPoint(x: 40, y: 0), timed(0.3, "easeIn")), (CGPoint(x: 5, y: -7), timed(0.3, "easeIn"))], timed(0.3, "easeIn"), (CGPoint(x: 40, y: 0), timed(0.3, "easeIn")), timed(0.3, "easeIn")),
        ("fade+y6", [(CGPoint(x: 0, y: 6), own)], own, (CGPoint(x: 0, y: 6), own), own),
        ("fade/0.4+y6", [(CGPoint(x: 0, y: 6), timed(0.4, "easeInOut"))], timed(0.4, "easeInOut"), (CGPoint(x: 0, y: 6), timed(0.4, "easeInOut")), timed(0.4, "easeInOut")),
        ("fade/0.4/spring+x-9", [(CGPoint(x: -9, y: 0), soft)], soft, (CGPoint(x: -9, y: 0), timed(0.4, "easeInOut")), soft),
        ("slideLeft@0", [(CGPoint(x: 0, y: 0), own)], nil, (CGPoint(x: 0, y: 0), own), nil)
    ]

    func testASideEntersByItsSharedSlideOffsetAndFade() throws {
        for (name, shifts, fadeIn, _, _) in Self.sides {
            let view = try box(".transition(\"\(name)\").animation(duration: 0.7, curve: \"easeIn\")")
            show(view, true)
            let layer = try layer(view), slides = name.hasPrefix("slide")
            for (key, shift) in zip(slides ? ["appear", "appearOffset"] : ["appearOffset"], shifts) {
                let move = try XCTUnwrap(layer.animation(forKey: key) as? CABasicAnimation, "\(name) \(key)")
                XCTAssertEqual(move.keyPath, "position", name)
                XCTAssertTrue(move.isAdditive, name)
                XCTAssertEqual(point(move.fromValue), shift.offset, name)
                XCTAssertEqual(point(move.toValue), .zero, name)
                try check(move, shift.curve, "\(name) \(key)")
            }
            XCTAssertEqual(layer.animation(forKey: "appearOffset") != nil, name.contains("+"), name)
            XCTAssertEqual(layer.animation(forKey: "appearOpacity") != nil, slides && fadeIn != nil, name)
            if let fadeIn {
                XCTAssertEqual(try start(layer, slides ? "appearOpacity" : "appear"), 0, name)
                try check(layer.animation(forKey: slides ? "appearOpacity" : "appear"), fadeIn, name)
            }
        }
    }

    func testASideLeavesByItsSharedSlideOffsetAndFade() throws {
        for (name, _, _, shift, fadeOut) in Self.sides {
            let view = try box(".transition(\"|\(name)\").animation(duration: 0.7, curve: \"easeIn\")")
            show(view, true)
            let layer = try layer(view)
            layer.removeAllAnimations()
            CATransaction.flush()
            show(view, false)
            XCTAssertNotNil(layer.superlayer, name)
            let moves = (layer.animationKeys() ?? []).compactMap { layer.animation(forKey: $0) as? CABasicAnimation }.filter { $0.keyPath == "position" }
            XCTAssertEqual(moves.count, 1, name)
            if let move = moves.first {
                XCTAssertTrue(move.isAdditive, name)
                XCTAssertFalse(move.isRemovedOnCompletion, name)
                XCTAssertEqual(move.fillMode, .forwards, name)
                XCTAssertEqual(point(move.fromValue), .zero, name)
                XCTAssertEqual(point(move.toValue), shift.offset, name)
                try check(move, shift.curve, name)
            }
            XCTAssertEqual(layer.opacity, fadeOut == nil ? 1 : 0, name)
            XCTAssertEqual((layer.animation(forKey: "retire") as? CABasicAnimation)?.keyPath, fadeOut == nil ? "position" : "opacity", name)
            if let fadeOut {
                XCTAssertEqual(try start(layer), 1, name)
                try check(layer.animation(forKey: "retire"), fadeOut, name)
            }
        }
    }

    func testOnlyAnExitThatDoesNotSlideBlurs() throws {
        for (name, blurs) in [("fade/0.4+blur6", true), ("slideRight/0.4+blur6", false), ("slideRightFade/0.4+blur6", false)] {
            let view = try box(".transition(\"|\(name)\")")
            show(view, true)
            let layer = try layer(view)
            show(view, false)
            XCTAssertEqual(layer.animation(forKey: LoomBlur.animationKey) != nil, blurs, name)
        }
    }

    func testARemovedViewPlaysTheExitOfTheLayerThatLeaves() throws {
        let cases: [(outer: String, inner: String, leaves: Double?)] = [
            ("", "fade|fade/0.6", 0.6), ("", "none", nil), ("", "fade", 0.3), ("fade|fade/0.4", "fade|fade/0.6", 0.4), ("fade", "fade|fade/0.6", 0.3), ("none", "fade|fade/0.6", 0.6), ("none", "", nil)
        ]
        for (outer, inner, leaves) in cases {
            let view = try view("""
            state shown = true
            ZStack(alignment: .topLeading) {
                Rect().frame(width: 50, height: 50).fill(.red)
                if shown { HStack { Rect().frame(width: 40, height: 30).fill(.blue).transition("\(inner)").id("box") }.transition("\(outer)").id("row") }
            }
            """, structural: 0.3)
            let box = try layer(view), top = view.element(id: "row")?.renderObject as? LoomLayer ?? box, name = "\(outer) \(inner)"
            show(view, false)
            XCTAssertEqual(top.superlayer != nil, leaves != nil, name)
            XCTAssertEqual(top.animation(forKey: "retire")?.duration, leaves, name)
            XCTAssertTrue(top === box || box.animation(forKey: "retire") == nil, name)
        }
    }
}
