import Foundation
import LoomCore

extension LoomView {
    public var focusesCodeField: Bool { focusedKeyField is CodeFieldLayer }

    var codeFieldNames: LoomCodeFieldNames { LoomCodeFieldNames { runtime.environment?.localized($0) } }

    func codeField(at p: CGPoint) -> (CodeFieldLayer, Int)? {
        guard renderer.codeFieldsCount > 0, let e = uncoveredControl(.codeField, at: p), let layer = e.renderObject as? CodeFieldLayer else { return nil }
        guard let index = layer.cell(at: layer.convert(p, from: content)) else { return nil }
        return (layer, index)
    }

    func codeFieldMouseDown(_ p: CGPoint) -> Bool {
        guard let (layer, index) = codeField(at: p) else { return false }
        layer.view = self
        layer.focus(index)
        return true
    }
}

final class CodeFieldLayer: LoomPageKeyField, LoomInkedField {
    struct Style: Equatable {
        var text: CGColor
        var locked: CGColor
        var fill: CGColor
        var accent: CGColor

        init(_ theme: LoomTheme) {
            text = theme.color(nil, default: "text")
            locked = theme.color(nil, default: "secondary")
            fill = theme.color(nil, default: "surface")
            accent = theme.color(nil, default: "accent")
        }
    }

    weak var inkPlace: CALayer? { didSet { gatherInk() } }
    var inkLayers: [CALayer] { cells.map(\.layer) }
    let responder = LoomCodeFieldResponder()
    private(set) var palette = Style(.light)
    private(set) var label = ""
    private weak var secret: LoomSecretField?

    private(set) var digits: [Int?] = []
    private(set) var focusedCell: Int?
    private var lastShake = 0.0, holdsFocus = false
    private(set) var locked = false
    private(set) var cells: [LoomCodeCell] = []
    private var axCells: [LoomCodeCellElement] = []
    private(set) lazy var accessibilityGroup = LoomCodeFieldAccessibility(self)

    override init() {
        super.init()
        responder.field = self
    }

    override init(layer: Any) { super.init(layer: layer) }

    required init?(coder: NSCoder) { fatalError() }

    override var contentsScale: CGFloat {
        didSet { if contentsScale != oldValue { restyle() } }
    }

    override var keyResponder: LoomKeyFieldResponder { responder }
    var acceptsFocus: Bool { true }
    var code: String { digits.compactMap { $0 }.map(String.init).joined() }
    var names: LoomCodeFieldNames { view?.codeFieldNames ?? LoomCodeFieldNames { _ in nil } }
    private var places: LoomCodeCells { LoomCodeCells(count: cells.count, in: bounds.size) }
    private var scale: CGFloat { max(1, contentsScale) }

    override func reset() {
        super.reset()
        secret?.detach(self)
        secret = nil
        forget()
        LoomLayerTransaction.still { cells.forEach { $0.layer.removeFromSuperlayer() } }
        (cells, digits, focusedCell, axCells) = ([], [], nil, [])
        locked = false
        label = ""
    }

    override func configure(_ e: Element, theme: LoomTheme) {
        let palette = Style(theme)
        if palette != self.palette {
            self.palette = palette
            restyle()
        }
        label = e.style.accessibilityLabel
        if keepsNoCode, !code.isEmpty { forget() }
        let animated = !digits.isEmpty
        LoomLayerTransaction.still {
            if digits.isEmpty { rebuild(max(1, e.style.columns)) }
            if e.style.disabled != locked {
                locked = e.style.disabled
                restyle()
            }
            refresh(animated: animated)
        }
        let name = e.style.secretField
        if !name.isEmpty, let view {
            let field = view.secretField(name)
            if field !== secret || !field.isAttached(self) {
                secret = field
                field.attach(self)
            }
        }
    }

    private var keepsNoCode: Bool { owner?.style.secretField.isEmpty == true && owner?.style.binding == nil }

    private func forget() {
        if let owner, let id = view?.rustPage?.identity(of: owner) { _ = view?.rustPage?.observe([.string("forgetCode"), id]) }
    }

    private func refresh(animated: Bool, speaks: Bool = false) {
        guard let owner, let state = view?.rustPage?.code(of: owner) else { return }
        if state.digits.count != digits.count { rebuild(state.digits.count) }
        let last = focusedCell
        focusedCell = holdsFocus ? state.focused : nil
        for (i, digit) in state.digits.enumerated() where digits[i] != digit {
            digits[i] = digit
            cells[i].show(digit, color: digitColor, scale: scale, animated: animated)
        }
        restyle()
        if speaks, let cell = focusedCell, cell != last { axCells[cell].announceFocus() }
        if let cell = state.shaken, state.start != lastShake {
            lastShake = state.start
            shake(cell)
        }
    }

    private func rebuild(_ count: Int) {
        while cells.count > count { cells.removeLast().layer.removeFromSuperlayer() }
        while cells.count < count {
            let cell = LoomCodeCell()
            ink.addSublayer(cell.layer)
            cells.append(cell)
        }
        digits = Array(digits.prefix(count)) + Array(repeating: nil, count: max(0, count - digits.count))
        axCells = (0..<count).map { LoomCodeCellElement(self, index: $0) }
        restyle()
        layoutCells()
        setNeedsLayout()
    }

    private func restyle() {
        let outlined = locked ? nil : focusedCell
        LoomLayerTransaction.still {
            for (i, cell) in cells.enumerated() {
                cell.paint(digits[i], fill: palette.fill, border: outlined == i ? palette.accent : .clear, color: digitColor, scale: scale)
            }
        }
    }

    private var digitColor: CGColor { locked ? palette.locked : palette.text }

    func cellFrame(_ i: Int) -> CGRect { places.frame(i) }

    override func layoutSublayers() {
        super.layoutSublayers()
        gatherInk()
        layoutCells()
    }

    private func layoutCells() {
        LoomLayerTransaction.still {
            let places = self.places
            for (i, cell) in cells.enumerated() { cell.place(in: places.frame(i), scale: scale) }
        }
    }

    func cell(at point: CGPoint) -> Int? {
        places.index(at: point)
    }

    func focus(_ index: Int) {
        guard cells.indices.contains(index), responder.acceptsFirstResponder, isFocused || view?.window?.makeFirstResponder(responder) == true else { return }
        if focusedCell != index { type([.int(18), .int(index), .int(index + 1)]) }
    }

    override func becameFocused() -> Bool {
        holdsFocus = true
        return super.becameFocused()
    }

    override func tookFocus() { refresh(animated: true) }

    override func resignedFocus() {
        super.resignedFocus()
        holdsFocus = false
        focusedCell = nil
        restyle()
    }

    override func answered(_ reply: LoomRustReader) {
        var reply = reply
        guard let flags = reply.byte() else { return }
        refresh(animated: true, speaks: true)
        if keepsNoCode, let view, !view.editedKeyFields.contains(where: { $0 === self }) { view.editedKeyFields.append(self) }
        if flags & 64 != 0 { LoomView.beep() }
        guard flags & 32 != 0, let reports = reply.count() else { return }
        for _ in 0..<reports {
            guard reply.count() != nil, let kind = reply.byte(), let value = reply.value() else { return }
            if kind == 1, let code = value.asString { submit(code) }
        }
    }

    private func submit(_ code: String) {
        if let view, let e = owner { view.keyFieldSubmitted(e, code) }
    }

    func press(_ key: LoomCodeFieldKey, code: UInt16, shift: Bool) {
        switch key {
        case let .digit(digit): type([.int(12), .string(String(digit))])
        case .refuse: type([.int(11), .string(""), .null, .int(0)])
        default: type([.int(11), .int(Int(code)), .null, .int(shift ? 1 << 17 : 0)])
        }
    }

    func invoke() {
        guard !locked else { return }
        if digits.contains(nil) { focusAndShakeEmpty() } else { submit(code) }
    }

    func shake(_ index: Int) { LoomView.addShake(to: cells[index].layer) }

    func focusAndShakeEmpty() {
        guard let empty = digits.firstIndex(of: nil), let owner, let id = view?.rustPage?.identity(of: owner) else { return }
        guard isFocused || responder.acceptsFirstResponder && view?.window?.makeFirstResponder(responder) == true else { return shake(empty) }
        type([.int(16), id, .int(2)])
    }

    func setSecretText(_ text: String) {
        guard let name = owner?.style.secretField else { return }
        _ = view?.rustPage?.observe([.string("secretField"), .string(name), .string(text)])
        refresh(animated: true)
    }

    func insert(_ values: [Int]) {
        guard values.count == digits.count, !locked else { return }
        if !isFocused { focus(0) }
        type([.int(13), .string(values.map(String.init).joined())])
    }

    func isCellFocused(_ index: Int) -> Bool { isFocused && focusedCell == index }

    func screenFrame(_ index: Int) -> CGRect {
        guard index < cells.count, let view else { return .zero }
        return view.screenRect(cellFrame(index), in: self)
    }

    func cellValue(_ index: Int) -> String { digits.indices.contains(index) ? digits[index].map(String.init) ?? "" : "" }

    func cellName(_ index: Int) -> String { names.cell(index, of: digits.count) }

    var accessibilityCells: [LoomCodeCellElement] { axCells }
}
