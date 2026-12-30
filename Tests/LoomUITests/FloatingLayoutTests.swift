import AppKit
import XCTest
import LoomCompiler
@testable import LoomUI

final class FloatingLayoutTests: XCTestCase {
    private func page(_ source: String = "Rect().fill(.background)") throws -> LoomView {
        LoomView(document: try LoomCompiler.compile(source), frame: CGRect(x: 0, y: 0, width: 320, height: 240), trust: .app)
    }

    private func host(_ page: LoomView) -> NSWindow {
        let window = makeWindow(page, frame: page.bounds)
        page.updateNow()
        addTeardownBlock { window.close() }
        return window
    }

    func testSheetGrowsBackAndKeepsItsScrollInsets() throws {
        let parent = try page()
        let body = try page("ScrollView { Rect().fill(.background).frame(width: 120, height: 400) }.fillWidth().fillHeight()")
        body.updateNow()
        body.setScrollInsets(top: 8, bottom: 5)
        let modal = LoomModalView.present(body, size: CGSize(width: 400, height: 200), in: parent, style: .init(sheet: .bottom), animated: false)
        defer { modal.close(.noneDelayed(0)) }
        XCTAssertEqual(modal.containerFrame, CGRect(x: 0, y: 40, width: 320, height: 200))
        XCTAssertEqual(body.frame, CGRect(x: 0, y: 0, width: 320, height: 200))
        XCTAssertEqual(body.firstScroll()?.contentInsetTop, 8)
        XCTAssertEqual(body.firstScroll()?.contentInsetBottom, 5)
        modal.view.setFrameSize(CGSize(width: 500, height: 160))
        XCTAssertEqual(modal.containerFrame, CGRect(x: 50, y: 0, width: 400, height: 160))
        modal.resize(CGSize(width: 240, height: 120), animated: false)
        XCTAssertEqual(modal.containerFrame, CGRect(x: 130, y: 40, width: 240, height: 120))
        body.setScrollInsets(top: 7, bottom: 11)
        XCTAssertEqual(body.firstScroll()?.contentInsetTop, 7)
        XCTAssertEqual(body.firstScroll()?.contentInsetBottom, 11)
        modal.close(.noneDelayed(0))
        XCTAssertEqual(body.firstScroll()?.contentInsetBottom, 11)
    }

    func testAPopoverLocationFollowsItsElementAndEndsWithIt() throws {
        let source = try page("""
        state shown = true
        state y = 200
        ZStack(alignment: .topLeading) {
            if shown { Rect().fill(.accent).frame(width: 20, height: 20).offset(x: 10, y: y).id("target") }
        }.background(.accent).fillWidth().fillHeight()
        """)
        _ = host(source)
        XCTAssertNil(source.popoverLocation("missing"))
        let held = try XCTUnwrap(source.popoverLocation("target"))
        XCTAssertEqual(held(), CGRect(x: 10, y: 200, width: 20, height: 20))
        source.runtime.set("y", .int(10))
        source.updateNow()
        XCTAssertEqual(held(), CGRect(x: 10, y: 10, width: 20, height: 20))
        source.isHidden = true
        XCTAssertNil(held())
        source.isHidden = false
        XCTAssertNotNil(held())
        source.runtime.set("shown", .bool(false))
        source.updateNow()
        XCTAssertNil(held())
        source.runtime.set("shown", .bool(true))
        source.updateNow()
        XCTAssertNil(held())
    }

    func testAPopoverLocationIsOnlyTheVisiblePartOfAScrolledAnchor() throws {
        let source = try page("""
        ZStack(alignment: .topLeading) {
            ScrollView {
                VStack(spacing: 0) {
                    Rect().frame(width: 20, height: 20).id("target")
                    Rect().frame(width: 20, height: 240)
                }
            }.frame(width: 100, height: 80).offset(x: 60, y: 80).id("list")
        }.fillWidth().fillHeight()
        """)
        _ = host(source)
        let list = try XCTUnwrap(source.element(id: "list"))
        let held = try XCTUnwrap(source.popoverLocation("target"))
        let top = source.rect(of: list).minY
        XCTAssertEqual(held()?.midY, top + 10)
        source.scroll(list, by: 10)
        XCTAssertEqual(held()?.midY, top + 5)
        source.scroll(list, by: 20)
        XCTAssertNil(held())
        XCTAssertNil(source.popoverLocation("target"))
        source.scroll(list, by: -30)
        XCTAssertNotNil(source.popoverLocation("target"))
    }

    func testPreviewDeclinesAccessibilityFocusUntilDetached() throws {
        let source = try page()
        let window = host(source)
        let body = try page("""
        VStack {
            KeyEntry(text: "1", selection: [0, 0]).id("entry")
            TimePicker(time: ["hours": 1, "minutes": 2]).id("time")
            CodeField(count: 4).id("code")
        }
        """)
        source.addSubview(body)
        body.updateNow()
        let entry = try XCTUnwrap(body.element(id: "entry")?.renderObject as? KeyEntryLayer)
        let time = try XCTUnwrap(body.element(id: "time")?.renderObject as? TimePickerLayer)
        let code = try XCTUnwrap(body.element(id: "code")?.renderObject as? CodeFieldLayer)
        let fields: [(NSAccessibilityElement, LoomKeyFieldResponder)] = [
            (entry.accessibilityEntry, entry.responder),
            (try XCTUnwrap(time.fieldAccessibilityElements.first), time.responder),
            (try XCTUnwrap(code.accessibilityCells.first), code.responder)
        ]
        XCTAssertTrue(fields.allSatisfy { $0.1.acceptsFirstResponder })
        let preview = LoomModalView.present(body, size: source.bounds.size, in: source, animated: false, options: .preserveFocus)
        for (field, responder) in fields {
            XCTAssertTrue(window.makeFirstResponder(source))
            XCTAssertFalse(responder.acceptsFirstResponder, String(describing: field))
            XCTAssertFalse(responder.becomeFirstResponder(), String(describing: field))
            field.setAccessibilityFocused(true)
            XCTAssertTrue(window.firstResponder === source)
        }
        preview.close(.noneDelayed(0))
        source.addSubview(body)
        for (field, responder) in fields {
            field.setAccessibilityFocused(true)
            XCTAssertTrue(window.firstResponder === responder, String(describing: field))
        }
    }

    func testPreviewLeavesKeysFocusAndHitsWithTheWindow() throws {
        let source = try page()
        let window = host(source)
        XCTAssertTrue(window.makeFirstResponder(source))
        let previousTarget = LoomModalView.resolveWindowTarget
        let previousEscape = LoomModalView.installWindowEscapeHandler
        defer {
            LoomModalView.resolveWindowTarget = previousTarget
            LoomModalView.installWindowEscapeHandler = previousEscape
        }
        LoomModalView.resolveWindowTarget = { _ in XCTFail("A preview cannot activate an overlay window"); return nil }
        LoomModalView.installWindowEscapeHandler = { _, _ in XCTFail("Unexpected Escape binding"); return nil }
        let body = try page(#"TextField("Name").secretField("name").id("name")"#)
        let nested = try page(#"CodeField(count: 4).secretField("code").id("code")"#)
        let preview = try XCTUnwrap(LoomModalView.present(body, size: CGSize(width: 100, height: 80), for: window,
                                                         style: .init(dim: nil, visualEffect: true), animated: false,
                                                         options: [.preserveFocus, .contentBelowBackground, .redirectMouseAfterClosing]))
        defer { preview.close(.noneDelayed(0)) }
        XCTAssertTrue(preview.isPresented)
        XCTAssertFalse(LoomModalView.hasModals(in: window))
        XCTAssertFalse(preview.routeKey(53))
        XCTAssertFalse(body.acceptsFirstResponder)
        body.addSubview(nested)
        for (page, id) in [(body, "name"), (nested, "code")] {
            page.updateNow()
            XCTAssertTrue(page.secretField(id).isAttached)
            XCTAssertNil(page.firstTextInputResponder())
            XCTAssertNil(page.textInputResponder(id: id))
            XCTAssertFalse(page.focusField(id: id))
            XCTAssertFalse(page.secretField(id).focus())
            page.moveFocus(forward: true)
            page.secretField(id).submit()
            XCTAssertTrue(window.firstResponder === source)
        }
        for point in [CGPoint(x: 12, y: 10), CGPoint(x: 160, y: 120)] {
            XCTAssertNil(preview.view.hitTest(point))
            XCTAssertTrue(source.hitTest(point) === source)
        }
        XCTAssertTrue(preview.isPresented)
        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: window)
        XCTAssertFalse(preview.isPresented)
        XCTAssertTrue(body.acceptsFirstResponder)
        XCTAssertNotNil(body.firstTextInputResponder())
        XCTAssertNotNil(nested.textInputResponder(id: "code"))
        XCTAssertTrue(window.firstResponder === source)
        let document = try LoomCompiler.compile(#"Media("modal:content").fillWidth().fillHeight().id("modal.content")"#)
        let chrome = LoomDocumentModal.Chrome(document: document, state: [:], context: .init(theme: .light, localize: { $0 }))
        weak var mounted: LoomDocumentModalView?
        autoreleasepool {
            let root = LoomDocumentModalView(frame: source.bounds, chrome: chrome)
            mounted = root
            root.isPassivePreview = true
            source.addSubview(root.view)
            root.contentView.addSubview(body)
        }
        XCTAssertNotNil(mounted)
        XCTAssertTrue(body.window === window)
        XCTAssertNil(body.firstTextInputResponder())
        XCTAssertFalse(body.secretField("name").focus())
        XCTAssertTrue(source.hitTest(CGPoint(x: 160, y: 120)) === source)
        XCTAssertTrue(window.firstResponder === source)
        mounted?.view.removeFromSuperview()
        XCTAssertNil(mounted)
    }

    func testATitleMovesWithTheTrackOfItsCarrier() throws {
        let document = try LoomCompiler.compile(#"state run = 0 on retitle() { run = run + 1 } VStack { Text("Title").id("title"); Text("Other").id("other"); Rect().keyframes(opacity: run > 0 ? [0, 1] : [], duration: 0.2, restart: run).id("modal.motion.title") }"#)
        let modal = LoomDocumentModalView(frame: CGRect(x: 0, y: 0, width: 320, height: 240), chrome: .init(document: document, state: [:], context: .init(theme: .light, localize: { $0 })))
        let window = makeWindow(modal.view)
        defer { window.close() }
        modal.play("retitle", [], onto: ["title": ["title"]])
        XCTAssertEqual(["title", "other"].map { modal.loomView.attachmentLayers(id: $0).map { $0.animationKeys() ?? [] } }, [[["loom.mirror.opacity"]], [[]]])
    }

    func testMorphKeepsTheOriginalContainerUntilTheNextUpdate() throws {
        let document = try LoomCompiler.compile("""
        state shown = true
        state boxWidth = 80
        ZStack(alignment: .topLeading) {
            if shown { Rect().fill(.accent).frame(width: boxWidth, height: 40).id("modal.container") }
        }.fillWidth().fillHeight()
        """)
        let chrome = LoomDocumentModal.Chrome(document: document, state: [:], context: .init(theme: .light, localize: { $0 }))
        let modal = LoomDocumentModalView(frame: CGRect(x: 0, y: 0, width: 320, height: 240), chrome: chrome)
        let host = modal.containerHost
        let original = try XCTUnwrap(modal.containerElement)
        XCTAssertTrue(host.superview === modal.loomView)
        XCTAssertTrue(host.element === original)

        modal.isMorphing = true
        modal.set(["shown": .bool(false)])
        XCTAssertNil(modal.containerElement)
        XCTAssertTrue(host.superview === modal.loomView)
        modal.set(["shown": .bool(true)])
        let replacement = try XCTUnwrap(modal.containerElement)
        XCTAssertFalse(replacement === original)
        XCTAssertTrue(host.element === original)

        modal.isMorphing = false
        modal.set(["boxWidth": .int(120)])
        XCTAssertTrue(host.element === replacement)
        XCTAssertEqual(host.frame.width, 120)

        modal.set(["shown": .bool(false)])
        XCTAssertNil(host.superview)
        XCTAssertTrue(modal.loomView.renderer.presentations.isEmpty)
        modal.set(["shown": .bool(true)])
        let restored = try XCTUnwrap(modal.containerElement)
        XCTAssertTrue(host.superview === modal.loomView)
        XCTAssertTrue(host.element === restored)
    }

    func testAPopoverLocationFollowsAWindowResizedInOneStep() throws {
        for fillsWindow in [true, false] {
            for width in [160, 600] as [CGFloat] {
                let source = try page("""
                HStack { Spacer(); Rect().frame(width: 40, height: 20).id("target") }.fillWidth()
                """)
                let window = host(source)
                if !fillsWindow {
                    let root = NSView(frame: source.bounds)
                    window.contentView = root
                    source.autoresizingMask = [.width, .height]
                    root.addSubview(source)
                    source.updateNow()
                }
                let held = try XCTUnwrap(source.popoverLocation("target"))
                window.setContentSize(NSSize(width: width, height: 240))
                RunLoop.current.run(until: Date().addingTimeInterval(0.05))
                XCTAssertEqual(held()?.maxX, width, "fills the window \(fillsWindow)")
                source.setFrameOrigin(NSPoint(x: 2000, y: 0))
                RunLoop.current.run(until: Date().addingTimeInterval(0.05))
                XCTAssertNil(held(), "the anchor left the window")
            }
        }
    }
}
