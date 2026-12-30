import LoomCore
import LoomCoreAnimationCA

extension LoomView {
    public var focusesKeyEntry: Bool { focusedKeyField is KeyEntryLayer }

    func keyEntry(at p: CGPoint) -> KeyEntryLayer? {
        guard renderer.keyEntriesCount > 0, let e = uncoveredControl(.keyEntry, at: p) else { return nil }
        return e.renderObject as? KeyEntryLayer
    }

    func keyEntryMouseDown(_ event: LoomInputEvent, _ p: CGPoint) -> Bool {
        guard let entry = keyEntry(at: p) else { return false }
        entry.view = self
        if entry.press(event, at: projectedPoint(fromView: p)) { keyEntryTracking = entry }
        return true
    }

    func keyEntryMouseDragged(_ event: LoomInputEvent) -> Bool {
        guard let entry = keyEntryTracking else { return false }
        entry.drag(event, at: projectedPoint(fromView: convert(event.locationInWindow, from: nil)))
        return true
    }

    func keyFieldSubmitted(_ e: Element, _ text: String) {
        LoomNativeControlChange.submit(text, of: e, in: runtime, field: secretFields[e.style.secretField])
    }

    func moveFocus(from entry: LoomLayer, forward: Bool) {
        if let owner = focusedKeyField?.owner, owner.renderObject === entry { focused = owner }
        moveFocus(forward: forward)
    }
}

class LoomPageKeyField: LoomLayer {
    weak var view: LoomView?
    private var editor: Value?
    private var press: [Value]?
    private var awaitsFocus = false

    var keyResponder: LoomKeyFieldResponder { fatalError() }
    var isFocused: Bool { view?.window?.firstResponder === keyResponder }

    func tookFocus() {}
    func leftWithoutPage() {}
    func answered(_ reply: LoomRustReader) {}

    func reset() {
        if isFocused { view?.window?.makeFirstResponder(nil) }
        (editor, press, awaitsFocus) = (nil, nil, false)
    }

    func becameFocused() -> Bool {
        let press = press
        self.press = nil
        awaitsFocus = true
        view?.rustPage?.whenIdle { [weak self] in
            guard let self, self.awaitsFocus else { return }
            self.awaitsFocus = false
            self.focusPage(press)
            self.tookFocus()
        }
        return true
    }

    func resignedFocus() {
        if awaitsFocus { awaitsFocus = false; return }
        let last = editor
        editor = nil
        if let last, let view, view.rustPage?.holds(last) == true {
            view.flushingNativeChange { view.rustPage?.leave(last) }
        } else {
            leftWithoutPage()
        }
    }

    private func focusPage(_ press: [Value]? = nil) {
        guard let view, let owner, let page = view.rustPage else { return }
        view.flushingNativeChange {
            if let press { page.type(press) }
            editor = page.editor(of: owner)
            guard editor == nil, let id = page.identity(of: owner) else { return }
            page.type([.int(16), id, .int(0)])
            editor = page.editor(of: owner)
        }
    }

    func type(_ event: [Value]) {
        guard isFocused, let page = view?.rustPage else { return }
        page.whenIdle { [weak self, editor] in self?.type(event, in: editor) }
    }

    private func type(_ event: [Value], in last: Value?) {
        guard let view else { return }
        view.flushingNativeChange {
            var reply = (last ?? editor).flatMap { view.rustPage?.type(event, in: $0) }
            if reply == nil, isFocused {
                focusPage()
                reply = editor.flatMap { view.rustPage?.type(event, in: $0) }
            }
            if let reply { answered(reply) }
        }
    }

    func press(_ event: LoomInputEvent, at p: CGPoint) -> Bool {
        let input: [Value] = [.int(16), .null, .double(p.x), .double(p.y), .int(event.clickCount), .bool(event.eventModifiers.contains(.shift))]
        if isFocused { type(input); return true }
        press = input
        defer { press = nil }
        return view?.window?.makeFirstResponder(keyResponder) == true
    }

    func allows(_ command: String) -> Bool {
        if editor.map({ view?.rustPage?.holds($0) }) != true, isFocused { focusPage() }
        return editor.flatMap { view?.rustPage?.observe([.string("editing"), $0, .string(command)]) }?.firstFlag == true
    }
}

final class KeyEntryLayer: LoomPageKeyField {
    let responder = LoomKeyEntryResponder()
    private(set) lazy var accessibilityEntry = LoomKeyEntryAccessibility(self)
    private(set) var shown = LoomKeyEntry()
    private(set) var locked = false
    private(set) var label = "", spoken = ""

    override init() {
        super.init()
        responder.field = self
    }

    override init(layer: Any) { super.init(layer: layer) }

    required init?(coder: NSCoder) { fatalError() }

    override var keyResponder: LoomKeyFieldResponder { responder }
    var acceptsFocus: Bool { true }
    var text: String { shown.text }
    var selection: Range<Int> { shown.selection }
    var takesEdits: Bool { !locked && !isBusy }

    override func reset() {
        super.reset()
        if view?.keyEntryTracking === self { view?.keyEntryTracking = nil }
        (shown, locked, label, spoken) = (LoomKeyEntry(), false, "", "")
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let last = shown
        shown = LoomKeyEntry(text: e.style.text, markers: e.style.markers)
        (locked, label, spoken) = (e.style.disabled, e.style.accessibilityLabel, e.style.accessibilityValue.asString ?? "")
        if isFocused { accessibilityEntry.post(text: shown.text != last.text, selection: shown.selection != last.selection) }
    }

    func send(_ record: Value) {
        if let view, let e = owner { view.nativeChanged(e, record) }
    }

    override func leftWithoutPage() { send(LoomKeyEntry.focus(false)) }

    func drag(_ event: LoomInputEvent, at p: CGPoint) {
        type([.int(21), .double(p.x), .double(p.y), .bool(event.eventModifiers.contains(.shift))])
    }

    func keyDown(_ event: LoomInputEvent) -> Bool {
        if event.keyCode == 48 {
            moveFocus(forward: !event.eventModifiers.contains(.shift))
        } else if takesEdits {
            if let name = LoomKeyNames.navigation(event.keyCode), name == "home" || name == "end" {
                type([.int(11), .string(name), .null, .int(event.eventModifiers.contains(.shift) ? 1 << 17 : 0)])
            } else { responder.interpret(event) }
        }
        return true
    }

    func insert(_ text: String) { type([.int(12), .string(text)]) }
    func perform(command: String) { type([.int(11), .string(""), .string(command), .int(0)]) }
    func validates(_ command: String?) -> Bool { command.map(allows) ?? true }
    func moveFocus(forward: Bool) { view?.moveFocus(from: self, forward: forward) }

    func paste() {
        if allows("paste:"), let text = LoomHostPasteboard.text { type([.int(13), .string(text)]) }
    }
}
