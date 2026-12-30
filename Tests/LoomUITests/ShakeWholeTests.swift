import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI

private final class ShakeInput: LoomNativeTextInput {
    let field = NSTextField()
    var shakes = 0
    var onSubmit: ((String) -> Void)?
    var view: NSView { field }
    var responder: NSResponder? { field }

    func update(_ element: Element, theme: LoomTheme, animated: Bool) {
        if field.stringValue != element.style.text { field.stringValue = element.style.text }
    }

    func frame(for rect: CGRect) -> CGRect { rect }

    func shake() { shakes += 1 }
}

final class ShakeWholeTests: LoomUITestCase {
    private var inputs: [String: ShakeInput] = [:]

    private func makeView() throws -> LoomView {
        let doc = try LoomCompiler.compile("""
        state a = "125"
        state b = ""
        VStack {
            HStack(spacing: 6) {
                Rect().frame(width: 24, height: 20)
                TextField("amount", text: $a).id("amount").frame(height: 20).fillWidth()
            }.id("card").padding(10).frame(height: 40).fillWidth().background(.card).cornerRadius(10)
            HStack {
                Rect().frame(width: 10, height: 10).background(.accent).id("dot")
                Text("plain")
            }.id("bare")
            TextField("other", text: $b).id("other").frame(height: 20)
            if b != "" { Rect().frame(height: 10).background(.accent).id("late") }
            List { for i in range(0, 3) key i { Text("row").background(.card).id("row_\\(i)") } }.frame(height: 60)
        }
        """)
        var context = LoomUIContext(theme: .light, localize: { $0 })
        context.nativeControls = [.textField]
        context.makeNativeControl = { [weak self] element, _ in
            guard element.kind == .textField else { return nil }
            let input = ShakeInput()
            self?.inputs[element.style.placeholder] = input
            return input
        }
        let view = LoomView(document: doc, context: context, frame: NSRect(x: 0, y: 0, width: 300, height: 200))
        view.wantsLayer = true
        return shown(view)
    }

    func testTheContainerAndTheNativeViewsInsideItShakeTogetherAndNothingElse() throws {
        let view = try makeView()
        let window = try XCTUnwrap(view.window)
        let inside = try XCTUnwrap(inputs["amount"])
        let outside = try XCTUnwrap(inputs["other"])
        let card = try XCTUnwrap(view.rustPage?.layers(id: "card").first)
        view.shakeWhole(id: "card")
        let fieldLayer = try XCTUnwrap(inside.field.layer)
        for layer in [card, fieldLayer] {
            let shake = try XCTUnwrap(layer.animation(forKey: "position") as? CABasicAnimation)
            XCTAssertEqual(shake.duration, 0.04)
            XCTAssertEqual(shake.repeatCount, 4)
            XCTAssertTrue(shake.autoreverses)
            XCTAssertEqual((shake.fromValue as? NSValue)?.pointValue.x, layer.position.x - 3)
            XCTAssertEqual((shake.toValue as? NSValue)?.pointValue.x, layer.position.x + 3)
        }
        XCTAssertNil(outside.field.layer?.animation(forKey: "position"), "a native view outside the container stays put")
        outside.field.frame = inside.field.frame
        view.shakeWhole(id: "card")
        XCTAssertNil(outside.field.layer?.animation(forKey: "position"), "overlap does not make the field a child")
        XCTAssertEqual(inside.shakes, 0, "the field isn't shaken on its own: no select-all")
        XCTAssertFalse(window.firstResponder === inside.field, "the focus doesn't move")
    }

    func testAContainerWithoutItsOwnLayerShakesItsChildrensLayers() throws {
        let view = try makeView()
        XCTAssertNil(view.element(id: "bare")?.renderObject as? CALayer)
        view.shakeWhole(id: "bare")
        XCTAssertEqual(["card", "dot"].map { view.attachmentLayers(id: $0).first?.animation(forKey: "position") != nil }, [false, true])
        XCTAssertNil(inputs["amount"]?.field.layer?.animation(forKey: "position"))
    }

    func testRowsOfAListAndViewsThatCameLaterShake() throws {
        let view = try makeView()
        view.runtime.set("b", .string("1"))
        view.updateNow()
        for id in ["late", "row_1"] {
            view.shakeWhole(id: id)
            XCTAssertEqual(Set(view.attachmentLayers(id: id).map { $0.animation(forKey: "position") != nil }), [true], id)
        }
    }

    func testAnUnknownIdOnlyBeeps() throws {
        let view = try makeView()
        view.shakeWhole(id: "missing")
        XCTAssertNil(inputs["amount"]?.field.layer?.animation(forKey: "position"))
    }
}
