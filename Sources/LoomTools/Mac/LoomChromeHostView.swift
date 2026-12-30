import AppKit
import LoomCompiler
import LoomCore
import LoomUI

extension EditorChromeDocuments {
    private static var cache: [String: Document] = [:]

    static func document(_ source: String) -> Document {
        if let cached = cache[source] { return cached }
        let doc = try! LoomCompiler.compile(source, trust: .app)
        cache[source] = doc
        return doc
    }
}

final class LoomChromeHostView: NSView {
    let loomView: LoomView
    var onEmit: ((String, [Value]) -> Void)?

    init(source: String, frame: NSRect = .zero) {
        let doc = EditorChromeDocuments.document(source)
        loomView = LoomView(document: doc, context: LoomUIContext(theme: EditorDesign.chromeTheme(dark: false), localize: { $0 }), initialState: [:], frame: frame, trust: .app)
        super.init(frame: frame)
        loomView.autoresizingMask = [.width, .height]
        loomView.onEmit = { [weak self] name, args in self?.onEmit?(name, args) }
        addSubview(loomView)
        updateAppearance()
    }

    required init?(coder: NSCoder) { fatalError() }

    func updateAppearance() {
        loomView.update(context: LoomUIContext(theme: EditorDesign.chromeTheme(dark: effectiveAppearance.loomIsDark), localize: { $0 }))
    }

    @available(macOS 10.14, *)
    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateAppearance()
    }

    func set(_ name: String, _ value: Value) {
        loomView.runtime.set(name, value)
    }

    func flush() {
        loomView.updateNow()
    }
}
