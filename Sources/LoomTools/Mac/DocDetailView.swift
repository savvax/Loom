import AppKit
import LoomUI
import LoomCompiler
import LoomCore

private extension EditorTint {
    var color: NSColor {
        switch self {
        case .teal: return .systemTeal
        case .purple: return .systemPurple
        case .blue: return .systemBlue
        case .orange: return .systemOrange
        case .green: return .systemGreen
        case .pink: return .systemPink
        case .indigo: return .loomIndigo
        case .red: return .systemRed
        case .brown: return .systemBrown
        case .secondary: return .secondaryLabelColor
        case let .custom(red, green, blue): return NSColor(srgbRed: red, green: green, blue: blue, alpha: 1)
        }
    }
}

private extension NSAttributedString {
    convenience init(_ runs: [EditorTextRun], font: (EditorTextRun.Face) -> NSFont, color: (EditorTextRun.Ink) -> NSColor = NSAttributedString.color) {
        let text = NSMutableAttributedString()
        for run in runs {
            var attributes: [Key: Any] = [.font: font(run.face), .foregroundColor: color(run.ink)]
            if run.underlined { attributes[.underlineStyle] = NSUnderlineStyle.single.rawValue }
            text.append(NSAttributedString(string: run.text, attributes: attributes))
        }
        self.init(attributedString: text)
    }

    static func color(_ ink: EditorTextRun.Ink) -> NSColor {
        switch ink {
        case .primary: return .labelColor
        case .secondary: return .secondaryLabelColor
        case .tertiary: return .tertiaryLabelColor
        case .accent: return .loomAccent
        }
    }

    static func codeFont(_ size: CGFloat, _ weight: LoomFontWeight = .regular) -> (EditorTextRun.Face) -> NSFont {
        { face in
            switch face {
            case .plain: return .systemFont(ofSize: size)
            case .code: return LoomFont.loomMonospaced(ofSize: size, weight: weight) as NSFont
            case .strongCode: return LoomFont.loomMonospaced(ofSize: size, weight: .bold) as NSFont
            }
        }
    }
}

final class PillBadgeView: NSView {
    private let label = NSTextField(labelWithString: "")

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 4
        label.font = NSFont.systemFont(ofSize: 9.5, weight: .semibold)
        label.textColor = .white
        label.alignment = .center
        label.lineBreakMode = .byClipping
        label.usesSingleLineMode = true
        label.maximumNumberOfLines = 1
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
    }

    required init?(coder: NSCoder) { fatalError() }

    func configure(_ badge: DocDetail.Badge, style: EditorBadgeStyle) {
        let tint = badge.tint.color, plate = style.whitePlate ? .white : tint
        label.stringValue = badge.text
        label.textColor = style.whiteText ? .white : tint
        layer?.backgroundColor = plate.withAlphaComponent(style.plate).cgColor
        layer?.borderWidth = style.borderWidth
        layer?.borderColor = style.border.map { plate.withAlphaComponent($0).cgColor }
        invalidateIntrinsicContentSize()
    }
}

final class FlippedStackHost: NSView {
    override var isFlipped: Bool { true }
}

enum DocPreviewAttachment {
    case color(NSColor, title: String, detail: String)
    case image(NSImage, title: String)
}

final class DocDetailView: NSView {
    private let scroll = NSScrollView()
    private let documentHost = FlippedStackHost()
    private let stack = NSStackView()
    private let previewCard = NSView()
    private let previewSwatch = NSView()
    private let previewImageView = NSImageView()
    private let previewTitle = NSTextField(labelWithString: "")
    private let previewSubtitle = NSTextField(labelWithString: "")
    private let titleLabel = NSTextField(labelWithString: "")
    private let kindBadge = PillBadgeView()
    private let trustBadge = PillBadgeView()
    private let categoryLabel = NSTextField(labelWithString: "")
    private let signatureCard = NSView()
    private let signatureLabel = NSTextField(wrappingLabelWithString: "")
    private let bodyLabel = NSTextField(wrappingLabelWithString: "")
    private let paramsHeader = NSTextField(labelWithString: "Parameters")
    private let paramsLabel = NSTextField(wrappingLabelWithString: "")
    private let returnsHeader = NSTextField(labelWithString: "Returns")
    private let returnsLabel = NSTextField(wrappingLabelWithString: "")
    private let exampleHeader = NSTextField(labelWithString: "Example")
    private let exampleCard = NSView()
    private let exampleLabel = NSTextField(wrappingLabelWithString: "")
    private let snippetHeader = NSTextField(labelWithString: "Definition")
    private let snippetCard = NSView()
    private let snippetLabel = NSTextField(wrappingLabelWithString: "")
    private let footerLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "Select an item to inspect its documentation.")
    private(set) var entry: LoomDocEntry?

    var footerHint: String? {
        didSet {
            footerLabel.stringValue = footerHint ?? ""
            footerLabel.isHidden = (footerHint ?? "").isEmpty || entry == nil
        }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        build()
    }

    required init?(coder: NSCoder) { fatalError() }

    private func styleCard(_ view: NSView, label: NSTextField) {
        view.wantsLayer = true
        view.layer?.cornerRadius = 6
        view.layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.055).cgColor
        view.layer?.borderWidth = 0.5
        view.layer?.borderColor = NSColor.loomSeparator.withAlphaComponent(0.6).cgColor
        label.font = (LoomFont.loomMonospaced(ofSize: 11, weight: .regular) as NSFont)
        label.textColor = .labelColor
        label.isSelectable = true
        label.maximumNumberOfLines = 0
        label.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 8),
            label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -8),
            label.topAnchor.constraint(equalTo: view.topAnchor, constant: 6),
            label.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -6),
        ])
    }

    private func styleSectionHeader(_ label: NSTextField) {
        label.font = NSFont.systemFont(ofSize: 10.5, weight: .semibold)
        label.textColor = .secondaryLabelColor
    }

    private func build() {
        titleLabel.font = (LoomFont.loomMonospaced(ofSize: 12.5, weight: .semibold) as NSFont)
        titleLabel.textColor = .labelColor
        titleLabel.lineBreakMode = .byTruncatingMiddle

        categoryLabel.font = NSFont.systemFont(ofSize: 10.5, weight: .regular)
        categoryLabel.textColor = .tertiaryLabelColor
        categoryLabel.lineBreakMode = .byTruncatingTail

        titleLabel.usesSingleLineMode = true
        titleLabel.maximumNumberOfLines = 1
        let badgeRow = NSStackView(views: [kindBadge, trustBadge, categoryLabel])
        badgeRow.orientation = .horizontal
        badgeRow.alignment = .centerY
        badgeRow.spacing = 6
        kindBadge.heightAnchor.constraint(equalToConstant: 16).isActive = true
        trustBadge.heightAnchor.constraint(equalToConstant: 16).isActive = true

        styleCard(signatureCard, label: signatureLabel)
        signatureLabel.font = (LoomFont.loomMonospaced(ofSize: 11, weight: .medium) as NSFont)

        bodyLabel.font = NSFont.systemFont(ofSize: 11.5)
        bodyLabel.textColor = .labelColor
        bodyLabel.isSelectable = true
        bodyLabel.maximumNumberOfLines = 0

        styleSectionHeader(paramsHeader)
        paramsLabel.font = NSFont.systemFont(ofSize: 11)
        paramsLabel.textColor = .labelColor
        paramsLabel.isSelectable = true
        paramsLabel.maximumNumberOfLines = 0

        styleSectionHeader(returnsHeader)
        returnsLabel.font = NSFont.systemFont(ofSize: 11)
        returnsLabel.textColor = .labelColor
        returnsLabel.isSelectable = true
        returnsLabel.maximumNumberOfLines = 0

        styleSectionHeader(exampleHeader)
        styleCard(exampleCard, label: exampleLabel)

        styleSectionHeader(snippetHeader)
        styleCard(snippetCard, label: snippetLabel)
        snippetLabel.font = (LoomFont.loomMonospaced(ofSize: 10.5, weight: .regular) as NSFont)

        footerLabel.font = NSFont.systemFont(ofSize: 10)
        footerLabel.textColor = .tertiaryLabelColor
        footerLabel.isHidden = true

        previewCard.wantsLayer = true
        previewCard.layer?.cornerRadius = 8
        previewCard.layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.055).cgColor
        previewCard.layer?.borderWidth = 0.5
        previewCard.layer?.borderColor = NSColor.loomSeparator.withAlphaComponent(0.6).cgColor
        previewSwatch.wantsLayer = true
        previewSwatch.layer?.cornerRadius = 6
        previewSwatch.layer?.borderWidth = 0.75
        previewSwatch.layer?.borderColor = NSColor.labelColor.withAlphaComponent(0.22).cgColor
        previewImageView.imageScaling = .scaleProportionallyUpOrDown
        previewTitle.font = (LoomFont.loomMonospaced(ofSize: 11.5, weight: .semibold) as NSFont)
        previewTitle.textColor = .labelColor
        previewSubtitle.font = (LoomFont.loomMonospaced(ofSize: 10.5, weight: .regular) as NSFont)
        previewSubtitle.textColor = .secondaryLabelColor
        for v in [previewSwatch, previewImageView, previewTitle, previewSubtitle] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            previewCard.addSubview(v)
        }
        NSLayoutConstraint.activate([
            previewSwatch.leadingAnchor.constraint(equalTo: previewCard.leadingAnchor, constant: 8),
            previewSwatch.centerYAnchor.constraint(equalTo: previewCard.centerYAnchor),
            previewSwatch.widthAnchor.constraint(equalToConstant: 28),
            previewSwatch.heightAnchor.constraint(equalToConstant: 28),
            previewImageView.leadingAnchor.constraint(equalTo: previewCard.leadingAnchor, constant: 8),
            previewImageView.centerYAnchor.constraint(equalTo: previewCard.centerYAnchor),
            previewImageView.widthAnchor.constraint(equalToConstant: 28),
            previewImageView.heightAnchor.constraint(equalToConstant: 28),
            previewTitle.leadingAnchor.constraint(equalTo: previewSwatch.trailingAnchor, constant: 10),
            previewTitle.trailingAnchor.constraint(equalTo: previewCard.trailingAnchor, constant: -8),
            previewTitle.topAnchor.constraint(equalTo: previewCard.topAnchor, constant: 6),
            previewSubtitle.leadingAnchor.constraint(equalTo: previewTitle.leadingAnchor),
            previewSubtitle.trailingAnchor.constraint(equalTo: previewCard.trailingAnchor, constant: -8),
            previewSubtitle.topAnchor.constraint(equalTo: previewTitle.bottomAnchor, constant: 2),
            previewSubtitle.bottomAnchor.constraint(equalTo: previewCard.bottomAnchor, constant: -6),
            previewCard.heightAnchor.constraint(greaterThanOrEqualToConstant: 42),
        ])
        previewCard.isHidden = true

        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 7
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 12, bottom: 10, right: 12)
        for v in [titleLabel, badgeRow, previewCard, signatureCard, bodyLabel, paramsHeader, paramsLabel, returnsHeader, returnsLabel, exampleHeader, exampleCard, snippetHeader, snippetCard, footerLabel] as [NSView] {
            stack.addArrangedSubview(v)
        }
        for fullWidth in [titleLabel, previewCard, signatureCard, bodyLabel, paramsLabel, returnsLabel, exampleCard, snippetCard] as [NSView] {
            let c = fullWidth.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -24)
            c.priority = .defaultHigh
            c.isActive = true
        }

        stack.translatesAutoresizingMaskIntoConstraints = false
        documentHost.addSubview(stack)
        documentHost.translatesAutoresizingMaskIntoConstraints = false
        pin(stack, to: documentHost)

        scroll.documentView = documentHost
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder
        scroll.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scroll)

        emptyLabel.font = NSFont.systemFont(ofSize: 11.5)
        emptyLabel.textColor = .tertiaryLabelColor
        emptyLabel.alignment = .center
        emptyLabel.translatesAutoresizingMaskIntoConstraints = false
        addSubview(emptyLabel)

        pin(scroll, to: self)
        pin(emptyLabel, to: self, .centerX, .centerY)
        NSLayoutConstraint.activate([
            documentHost.widthAnchor.constraint(equalTo: scroll.widthAnchor),
            emptyLabel.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: 12),
            emptyLabel.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -12),
        ])

        display(nil)
    }

    func display(_ doc: LoomDocEntry?, preview: DocPreviewAttachment? = nil) {
        entry = doc
        guard let doc else {
            scroll.isHidden = true
            emptyLabel.isHidden = false
            previewCard.isHidden = true
            return
        }
        scroll.isHidden = false
        emptyLabel.isHidden = true

        switch preview {
        case let .color(color, title, detail):
            previewCard.isHidden = false
            previewSwatch.isHidden = false
            previewImageView.isHidden = true
            previewSwatch.layer?.backgroundColor = color.cgColor
            previewTitle.stringValue = title
            previewSubtitle.stringValue = detail
        case let .image(image, title):
            previewCard.isHidden = false
            previewSwatch.isHidden = true
            previewImageView.isHidden = false
            previewImageView.image = image
            previewTitle.stringValue = title
            previewSubtitle.stringValue = DocDetail.sizeText(image.size)
        case nil:
            previewCard.isHidden = true
        }

        let detail = DocDetail(doc)
        titleLabel.stringValue = detail.title
        kindBadge.configure(detail.kind, style: .solid)
        if let trust = detail.trust { trustBadge.configure(trust, style: .subtle) }
        trustBadge.isHidden = detail.trust == nil
        categoryLabel.stringValue = detail.category
        signatureLabel.stringValue = detail.signature
        bodyLabel.stringValue = detail.body
        bodyLabel.isHidden = detail.body.isEmpty
        show(detail.parameters, in: paramsLabel, under: paramsHeader)
        show(detail.returns, in: returnsLabel, under: returnsHeader)
        show(detail.example, in: exampleLabel, exampleCard, under: exampleHeader)
        show(detail.snippet, in: snippetLabel, snippetCard, under: snippetHeader)

        footerLabel.isHidden = (footerHint ?? "").isEmpty
        scroll.documentView?.scroll(.zero)
        needsLayout = true
    }

    private func show(_ runs: [EditorTextRun]?, in label: NSTextField, under header: NSTextField) {
        header.isHidden = runs == nil
        label.isHidden = runs == nil
        guard let runs else { return }
        LoomCoreTextBackend.Label(input: NSAttributedString(runs, font: NSAttributedString.codeFont(11, .medium))).apply(to: label)
    }

    private func show(_ code: String?, in label: NSTextField, _ card: NSView, under header: NSTextField) {
        header.isHidden = code == nil
        card.isHidden = code == nil
        if let code { label.stringValue = code }
    }

    func fittingHeight(forWidth width: CGFloat) -> CGFloat {
        frame = NSRect(x: 0, y: 0, width: width, height: 800)
        layoutSubtreeIfNeeded()
        return max(96, stack.fittingSize.height + 4)
    }

    var renderedText: String {
        entry?.formattedDocumentation ?? ""
    }
}

private extension NSPanel {
    convenience init(editorSize: CGSize) {
        self.init(contentRect: CGRect(origin: .zero, size: editorSize), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        isFloatingPanel = true
        hasShadow = true
        backgroundColor = .clear
        isOpaque = false
        hidesOnDeactivate = true
    }

    func setEditorContent(_ views: NSView..., radius: CGFloat, menuStyle: Bool = false) {
        let effect = NSVisualEffectView()
        effect.material = menuStyle ? .menu : .popover
        effect.state = .active
        effect.wantsLayer = true
        effect.layer?.cornerRadius = radius
        effect.layer?.masksToBounds = true
        effect.layer?.borderWidth = menuStyle ? 0.75 : 0.5
        effect.layer?.borderColor = (menuStyle ? NSColor.loomSeparator.withAlphaComponent(0.8) : NSColor.loomSeparator).cgColor
        for view in views { effect.addSubview(view) }
        contentView = effect
    }

    func place(_ layout: EditorPopupLayout, size: CGSize, anchor: CGRect, parent: NSWindow) {
        let frame = layout.frame(size: size, anchor: anchor, screen: parent.screen?.visibleFrame, parent: parent.frame)
        hidesOnDeactivate = parent.canBecomeKey
        setFrame(frame, display: layout != .completion)
    }

    func hideEditorPopup() {
        guard isVisible || parent != nil else { return }
        parent?.removeChildWindow(self)
        orderOut(nil)
    }
}

final class CompletionPopup: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    private let panel = NSPanel(editorSize: CGSize(width: CompletionList.widthWithDetail, height: 274))
    private let table = NSTableView()
    private let scroll = NSScrollView()
    private let divider = NSView()
    private let detailView = DocDetailView()
    private var list = CompletionList()
    var onAccept: ((LoomCompletionItem) -> Void)?

    var items: [LoomCompletionItem] { list.items }
    var range: NSRange { list.range }
    var isVisible: Bool { panel.isVisible }
    var selected: LoomCompletionItem? { list.item(at: table.selectedRow) }
    var selectedDoc: LoomDocEntry? { selected?.doc }

    override init() {
        super.init()
        let column = NSTableColumn(identifier: .init("item"))
        column.width = CompletionList.listWidth - 16
        table.addTableColumn(column)
        table.headerView = nil
        table.rowHeight = CompletionList.rowHeight
        table.intercellSpacing = .zero
        table.backgroundColor = .clear
        if #available(macOS 11.0, *) { table.style = .plain }
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.doubleAction = #selector(doubleClicked)
        table.refusesFirstResponder = true

        scroll.documentView = table
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true

        divider.wantsLayer = true
        divider.layer?.backgroundColor = NSColor.loomSeparator.cgColor

        panel.setEditorContent(scroll, divider, detailView, radius: 10, menuStyle: true)
    }

    func show(items: [LoomCompletionItem], range: NSRange, partial: String, anchor: NSRect, parent: NSWindow) {
        list = CompletionList(items: items, range: range, partial: partial)
        table.reloadData()
        panel.place(.completion, size: list.size, anchor: anchor, parent: parent)
        let bounds = panel.contentView!.bounds
        let width = CompletionList.listWidth
        scroll.frame = CGRect(x: 0, y: 4, width: width, height: bounds.height - 8)
        divider.isHidden = !list.hasDetail
        detailView.isHidden = !list.hasDetail
        if list.hasDetail {
            divider.frame = CGRect(x: width, y: 0, width: 1, height: bounds.height)
            detailView.frame = CGRect(x: width + 1, y: 0, width: bounds.width - width - 1, height: bounds.height)
        }
        select(0)
        if panel.parent == nil { parent.addChildWindow(panel, ordered: .above) }
        panel.orderFront(nil)
    }

    func hide() { panel.hideEditorPopup() }

    func move(_ delta: Int) {
        if let row = list.row(from: table.selectedRow, movingBy: delta) { select(row) }
    }

    private func select(_ row: Int) {
        table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
        table.scrollRowToVisible(row)
        detailView.display(selectedDoc)
    }

    @objc private func doubleClicked() {
        if let item = selected { onAccept?(item) }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { items.count }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { EmphasizedRow() }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("completion")
        let cell = (tableView.makeView(withIdentifier: id, owner: nil) as? DocEntryCell) ?? DocEntryCell(identifier: id)
        if let item = list.item(at: row) {
            cell.configure(EditorEntryRow(item, partial: list.partial))
        }
        return cell
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        detailView.display(selectedDoc)
    }
}

private final class EmphasizedRow: NSTableRowView {
    override var isEmphasized: Bool {
        get { true }
        set {}
    }
}

final class DocPopover {
    private let panel = NSPanel(editorSize: CGSize(width: EditorPopupLayout.documentationWidth, height: 220))
    private let detailView = DocDetailView()
    private(set) var currentDoc: LoomDocEntry?
    private(set) var anchorRange = NSRange(location: 0, length: 0)

    var isVisible: Bool { panel.isVisible }

    init() {
        detailView.footerHint = "⌘-click or ⌥-click to jump to the declaration"
        detailView.autoresizingMask = [.width, .height]
        panel.setEditorContent(detailView, radius: 9)
    }

    func show(_ doc: LoomDocEntry, range: NSRange, anchor: NSRect, parent: NSWindow, preview: DocPreviewAttachment? = nil) {
        currentDoc = doc
        anchorRange = range
        detailView.display(doc, preview: preview)
        let height = detailView.fittingHeight(forWidth: EditorPopupLayout.documentationWidth)
        panel.place(.documentation, size: EditorPopupLayout.documentationSize(fittingHeight: height), anchor: anchor, parent: parent)
        detailView.frame = panel.contentView!.bounds
        if panel.parent == nil { parent.addChildWindow(panel, ordered: .above) }
        if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion && parent.canBecomeKey && !panel.isVisible {
            panel.alphaValue = 0
            panel.orderFront(nil)
            NSAnimationContext.runAnimationGroup { ctx in
                ctx.duration = 0.12
                panel.animator().alphaValue = 1
            }
        } else {
            panel.alphaValue = 1
            panel.orderFront(nil)
        }
    }

    func hide() {
        currentDoc = nil
        panel.hideEditorPopup()
    }

    func contains(screenPoint: NSPoint) -> Bool {
        panel.isVisible && panel.frame.insetBy(dx: -8, dy: -8).contains(screenPoint)
    }
}

final class SignatureHelpPopover {
    private let panel = NSPanel(editorSize: CGSize(width: 400, height: 48))
    private let signatureField = NSTextField(wrappingLabelWithString: "")
    private let summaryField = NSTextField(wrappingLabelWithString: "")
    private let stack = NSStackView()
    private(set) var currentHelp: LoomSignatureHelp?

    var isVisible: Bool { panel.isVisible }

    init() {
        signatureField.maximumNumberOfLines = 2
        summaryField.font = NSFont.systemFont(ofSize: 10.5)
        summaryField.textColor = .secondaryLabelColor
        summaryField.maximumNumberOfLines = 2

        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 3
        stack.edgeInsets = NSEdgeInsets(top: 6, left: 10, bottom: 6, right: 10)
        stack.addArrangedSubview(signatureField)
        stack.addArrangedSubview(summaryField)
        stack.autoresizingMask = [.width, .height]
        panel.setEditorContent(stack, radius: 7)
    }

    static func signatureLabel(_ help: LoomSignatureHelp, fontSize: CGFloat = 11.5) -> LoomCoreTextBackend.Label {
        LoomCoreTextBackend.Label(input: NSAttributedString(help.popupRuns, font: NSAttributedString.codeFont(fontSize)))
    }

    func show(_ help: LoomSignatureHelp, anchor: NSRect, parent: NSWindow) {
        currentHelp = help
        Self.signatureLabel(help).apply(to: signatureField)
        summaryField.stringValue = help.popupSummary
        summaryField.isHidden = summaryField.stringValue.isEmpty
        let width = EditorPopupLayout.signatureWidth(measured: signatureField.attributedStringValue.size().width)
        signatureField.preferredMaxLayoutWidth = width - 20
        summaryField.preferredMaxLayoutWidth = width - 20
        stack.frame = NSRect(x: 0, y: 0, width: width, height: 120)
        stack.layoutSubtreeIfNeeded()
        let size = EditorPopupLayout.signatureSize(width: width, fittingHeight: stack.fittingSize.height)
        panel.place(.signature, size: size, anchor: anchor, parent: parent)
        stack.frame = panel.contentView!.bounds
        if panel.parent == nil { parent.addChildWindow(panel, ordered: .above) }
        panel.orderFront(nil)
    }

    func hide() {
        currentHelp = nil
        panel.hideEditorPopup()
    }
}

private final class DocEntryCell: NSTableCellView {
    private let badge = PillBadgeView()
    private let nameLabel = NSTextField(labelWithString: "")
    private let trustBadge = PillBadgeView()
    private let summaryLabel = NSTextField(labelWithString: "")
    private var currentRow: EditorEntryRow?

    init(identifier: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        self.identifier = identifier
        nameLabel.font = (LoomFont.loomMonospaced(ofSize: 11.5, weight: .regular) as NSFont)
        nameLabel.lineBreakMode = .byTruncatingTail
        nameLabel.usesSingleLineMode = true
        nameLabel.maximumNumberOfLines = 1
        summaryLabel.font = NSFont.systemFont(ofSize: 10.5)
        summaryLabel.textColor = .secondaryLabelColor
        summaryLabel.lineBreakMode = .byTruncatingTail
        summaryLabel.usesSingleLineMode = true
        summaryLabel.maximumNumberOfLines = 1
        for v in [badge, nameLabel, trustBadge, summaryLabel] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        textField = nameLabel
        NSLayoutConstraint.activate([
            badge.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            badge.topAnchor.constraint(equalTo: topAnchor, constant: 5),
            badge.widthAnchor.constraint(equalToConstant: 48),
            badge.heightAnchor.constraint(equalToConstant: 15),
            nameLabel.leadingAnchor.constraint(equalTo: badge.trailingAnchor, constant: 7),
            nameLabel.centerYAnchor.constraint(equalTo: badge.centerYAnchor),
            trustBadge.leadingAnchor.constraint(greaterThanOrEqualTo: nameLabel.trailingAnchor, constant: 6),
            trustBadge.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            trustBadge.centerYAnchor.constraint(equalTo: badge.centerYAnchor),
            trustBadge.heightAnchor.constraint(equalToConstant: 15),
            summaryLabel.leadingAnchor.constraint(equalTo: nameLabel.leadingAnchor),
            summaryLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            summaryLabel.topAnchor.constraint(equalTo: badge.bottomAnchor, constant: 3),
        ])
        nameLabel.setContentHuggingPriority(.defaultLow, for: .horizontal)
        nameLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        summaryLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    }

    required init?(coder: NSCoder) { fatalError() }

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet { applyColors() }
    }

    func configure(_ row: EditorEntryRow) {
        currentRow = row
        badge.configure(DocDetail.Badge(text: row.badge, tint: row.tint), style: .solid)
        summaryLabel.stringValue = row.summary
        if case let .name(name) = row.title { nameLabel.stringValue = name }
        applyColors()
    }

    private func applyColors() {
        guard let row = currentRow else { return }
        let selected = backgroundStyle == .emphasized
        let primary: NSColor = selected ? .white : .labelColor
        let secondary: NSColor = selected ? NSColor.white.withAlphaComponent(0.82) : .secondaryLabelColor
        if let runs = row.titleRuns {
            LoomCoreTextBackend.Label(input: NSAttributedString(runs, font: NSAttributedString.codeFont(11.5), color: { $0 == .primary ? primary : secondary })).apply(to: nameLabel)
        } else {
            nameLabel.textColor = primary
        }
        summaryLabel.textColor = secondary
        if let trust = row.trust { trustBadge.configure(trust, style: selected ? .selected : .subtle) }
        trustBadge.isHidden = row.trust == nil
    }
}
