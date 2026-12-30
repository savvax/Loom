import Foundation
import LoomCompiler
import LoomCore
import LoomUI

public final class LoomPreviewPane: LoomHostView, LoomConsentSubject {
    private struct Live {
        weak var pane: LoomPreviewPane?
    }

    private static var live: [Live] = []
    static var livePanes: [LoomPreviewPane] { live.compactMap(\.pane) }
    private static let compileQueue = DispatchQueue(label: "LoomPreviewPane.compile", qos: .userInitiated)
    private static let minimumSide: CGFloat = 120
    private static let gateDocument = Result { try LoomCompiler.compile(EditorChromeDocuments.consentGate, trust: .app) }

    public private(set) var configuration: LoomEditorConfiguration
    public private(set) var preview: LoomView?
    public var onChange: (() -> Void)?
    public var maxTreeRows = 400
    public var error: String? { session.error }
    public var blocked: (title: String, detail: String)? { session.blocked }
    public var events: [LoomPreviewEvent] { eventLog.events }
    public var maxEvents: Int {
        get { eventLog.maxEvents }
        set { eventLog.maxEvents = newValue }
    }
    public var source: String { session.source(fallback: configuration.source) }

    private let eventLog = LoomPreviewEventLog()
    private var session = LoomPreviewSessionState<EditorCompilation>(source: { $0.source })
    private(set) var consentGate: LoomView?
    private var revision = 0
    private var pendingCompile: DispatchWorkItem?
    private var pendingNotify = false

    public init(configuration: LoomEditorConfiguration, frame: CGRect = CGRect(x: 0, y: 0, width: 480, height: 600)) {
        self.configuration = configuration
        super.init(frame: frame)
        prepareCanvas()
        Self.live.removeAll { $0.pane == nil }
        Self.live.append(Live(pane: self))
    }

    public required convenience init(frame: CGRect) {
        self.init(configuration: LoomEditorConfiguration(title: "", source: "", context: LoomUIContext(theme: .light, localize: { $0 })), frame: frame)
    }

    deinit { pendingCompile?.cancel() }

    private var isDark: Bool { configuration.context.theme.isDark }
    private var previewFrame: CGRect { CGRect(x: 0, y: 0, width: max(Self.minimumSide, bounds.width), height: max(Self.minimumSide, bounds.height)) }

#if LOOM_PORTABLE
    public override func frameSizeDidChange(from previous: CGSize) {
        super.frameSizeDidChange(from: previous)
        fillPane()
    }
#else
    required init?(coder: NSCoder) { nil }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        prepareCanvas()
        consentGate?.update(context: gateContext)
    }

    public override func setFrameSize(_ newSize: CGSize) {
        super.setFrameSize(newSize)
        fillPane()
    }
#endif

    private func fillPane() {
        preview?.frame = previewFrame
        consentGate?.frame = bounds
    }

    public func configure(_ configuration: LoomEditorConfiguration) {
        release()
        self.configuration = configuration
        prepareCanvas()
        eventLog.clear()
        update(source: configuration.source, immediately: true)
    }

    public func update(source text: String, immediately: Bool = false) {
        pendingCompile?.cancel()
        revision += 1
        let ticket = revision, configuration = configuration
        let work = DispatchWorkItem { [weak self] in
            let done = DispatchSemaphore(value: 0)
            let thread = Thread {
                let result = autoreleasepool { Result { try EditorCompilation(text, configuration: configuration) } }
                DispatchQueue.main.async {
                    guard let self, self.revision == ticket else { return }
                    self.pendingCompile = nil
                    self.apply(result)
                }
                done.signal()
            }
            thread.stackSize = 64 * 1024 * 1024
            thread.qualityOfService = .userInitiated
            thread.start()
            done.wait()
        }
        pendingCompile = work
        Self.compileQueue.asyncAfter(deadline: .now() + (immediately ? 0 : 0.12), execute: work)
    }

    func apply(_ result: Result<EditorCompilation, Error>) {
        switch result {
        case let .failure(error): session.fail(error)
        case let .success(compiled):
            let problem = configuration.validatesBeforePreview ? configuration.validate?(compiled.document) : nil
            let consent = problem == nil ? LoomEditorConsent.installed?.check(self, compiled.document, compiled.source) ?? .allowed : .allowed
            switch session.evaluate(compiled, validatesBeforePreview: configuration.validatesBeforePreview, preValidationError: problem, consent: consent) {
            case .show:
                show(compiled.document)
                session.activate(compiled)
                if !configuration.validatesBeforePreview, let problem = configuration.validate?(compiled.document) {
                    session.fail(LoomCompilation.Failure(message: problem))
                }
            case let .blocked(title, detail): block(title: title, detail: detail)
            case .error, .recompile: break
            }
        }
        onChange?()
    }

    private func show(_ document: Document) {
        closeGate()
        if let preview {
            configuration.documentScope?.detach(preview.runtime)
            preview.update(context: configuration.context, document: document)
            _ = configuration.documentScope?.attach(preview.runtime)
            return
        }
        let view = LoomView(document: document, context: configuration.context, initialState: configuration.initialState, frame: previewFrame,
                            images: configuration.images, media: configuration.media, trust: configuration.trust, rendersInitially: false)
        view.routesKeys = true
        view.onEmit = { [weak self] name, arguments in self?.record(name, arguments) }
        view.onUpdate = { [weak self] _ in self?.notifySoon() }
        _ = configuration.documentScope?.attach(view.runtime)
        preview = view
        stage(view)
        view.updateNow()
    }

    private func block(title: String, detail: String) {
        stopPreview()
        if consentGate == nil { openGate() }
        consentGate?.runtime.set("title", .string(title))
        consentGate?.runtime.set("detail", .string(detail))
        consentGate?.updateNow()
    }

    private var gateContext: LoomUIContext {
#if LOOM_PORTABLE
        let theme = CodeEditorInk(isDark: isDark).theme()
#else
        let theme = EditorDesign.chromeTheme(dark: effectiveAppearance.loomIsDark)
#endif
        return LoomUIContext(theme: theme, localize: { $0 })
    }

    private func openGate() {
        guard let document = try? Self.gateDocument.get() else { return }
        let gate = LoomView(document: document, context: gateContext, frame: bounds, trust: .app, rendersInitially: false)
        gate.onEmit = { [weak self] name, _ in
            if name == "review" { self?.reviewConsent() }
        }
        addSubview(gate)
        consentGate = gate
    }

    private func closeGate() {
        consentGate?.removeFromSuperview()
        consentGate = nil
    }

    private func prepareCanvas() {
#if LOOM_PORTABLE
        backgroundColor = CodeEditorInk.color(EditorDesignPalette.canvasBackground(dark: isDark))
#else
        backgroundColor = EditorDesignPalette.canvasBackground(dark: effectiveAppearance.loomIsDark).color.cgColor
#endif
    }

    private func stage(_ view: LoomView?) {
        if let view { addSubview(view) } else { preview?.removeFromSuperview() }
    }

    public static func recheckConsent() {
        for pane in livePanes {
            if let pending = pane.session.blockedCompilation ?? pane.session.compilation {
                pane.apply(.success(pending))
            }
        }
    }

    public func reviewConsent() {
        guard let pending = session.blockedCompilation, let consent = LoomEditorConsent.installed else { return }
        consent.review(self, pending.document, pending.source) { [weak self] in
            guard let self else { return }
            switch session.reviewConsent(pending) {
            case .show:
                show(pending.document)
                onChange?()
            case .recompile: update(source: source, immediately: true)
            case .blocked, .error: break
            }
        }
    }

    private func record(_ name: String, _ arguments: [Value]) {
        let redactor = preview?.runtime.redactor()
        eventLog.append(name: name, arguments: arguments, redact: { redactor?.value($0) })
        notifySoon()
    }

    public func clearEvents() {
        eventLog.clear()
        onChange?()
    }

    private func notifySoon() {
        guard !pendingNotify else { return }
        pendingNotify = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
            self?.pendingNotify = false
            self?.onChange?()
        }
    }

    public var stateSlots: [LoomPreviewStateSlot] {
        guard let preview, let compilation = session.compilation else { return [] }
        let redactor = preview.runtime.redactor()
        return compilation.document.state.map { slot in
            LoomPreviewStateSlot(name: slot.name, value: redactor.value(preview.runtime.value(of: slot.name) ?? .null).literal)
        }
    }

    public func setState(_ name: String, literal: String) throws {
        guard let preview, session.compilation?.document.state.contains(where: { $0.name == name }) == true,
              let value = try EditorCompilation.stateValue(literal, trust: configuration.trust) else { return }
        preview.runtime.set(name, value)
        preview.updateNow()
        onChange?()
    }

    public var treeRows: [LoomPreviewTreeRow] {
        guard let preview, let root = preview.runtime.root else { return [] }
        return EditorTreeModel.rows(root: root, limit: maxTreeRows) { element, index, depth in
            LoomPreviewTreeRow(index: index, depth: depth, kind: "\(element.kind)", identifier: element.style.id, frame: preview.renderedFrame(element),
                               layers: Self.layerCount(element), flags: EditorTreeModel.flags(element))
        }
    }

    private static func layerCount(_ element: Element) -> Int {
#if LOOM_PORTABLE
        return 0
#else
        func count(_ layer: CALayer) -> Int { 1 + (layer.sublayers ?? []).reduce(0) { $0 + count($1) } }
        return (element.renderObject as? CALayer).map(count) ?? element.children.reduce(0) { $0 + layerCount($1) }
#endif
    }

    private func stopPreview() {
        if let preview {
            configuration.documentScope?.detach(preview.runtime)
            preview.runtime.stopSources()
            preview.runtime.cancelScheduledActions()
            preview.runtime.cancelPendingAwaits()
            preview.onEmit = nil
            preview.onUpdate = nil
        }
        stage(nil)
        preview = nil
        session.stopPreview()
    }

    public func release() {
        pendingCompile?.cancel()
        pendingCompile = nil
        revision += 1
        closeGate()
        stopPreview()
        session.release()
    }
}
