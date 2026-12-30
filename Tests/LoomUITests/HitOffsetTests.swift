import AppKit
import XCTest
@testable import LoomCompiler
@testable import LoomCore
@testable @_spi(LoomTools) import LoomUI

private final class PointerWindow: NSWindow {
    var cursor = CGPoint.zero
    override var mouseLocationOutsideOfEventStream: NSPoint { cursor }
}

final class HitOffsetTests: LoomUITestCase {
    private var boxes: [String: NSView] = [:]

    override func tearDown() {
        boxes = [:]
        super.tearDown()
    }

    private func makeView(_ source: String, window: NSWindow? = nil, trust: LoomTrust = .app, configure: (LoomView) -> Void = { _ in }) throws -> LoomView {
        let frame = NSRect(x: 0, y: 0, width: 300, height: 400)
        let window = window ?? NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let container = FlippedContainer(frame: frame)
        let view = LoomView(document: try Document(data: LoomCompiler.compile(source).encoded()), frame: container.bounds, trust: trust)
        configure(view)
        view.media = { [weak self] e, _ in
            let box = EmptyControl()
            self?.boxes[e.style.image] = box.view
            return box
        }
        container.addSubview(view)
        window.contentView = container
        windows.append(window)
        view.updateNow()
        CATransaction.flush()
        return view
    }

    private func event(_ type: NSEvent.EventType, _ view: LoomView, _ p: CGPoint) throws -> NSEvent {
        let window = try XCTUnwrap(view.window)
        return try XCTUnwrap(NSEvent.mouseEvent(with: type, location: view.convert(p, to: nil), modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            eventNumber: 0, clickCount: type == .mouseMoved ? 0 : 1, pressure: type == .leftMouseUp || type == .mouseMoved ? 0 : 1))
    }

    private func click(_ view: LoomView, _ p: CGPoint) throws {
        view.mouseDown(with: try event(.leftMouseDown, view, p))
        view.mouseUp(with: try event(.leftMouseUp, view, p))
    }

    func testThemeSwitchDoesNotRepeatTheRenderPass() throws {
        let view = try makeView(Self.fixture("hit-offset-theme-switch-keeps-pointer-backgrounds-in-the-new-palette"))
        view.mouseMoved(with: try event(.mouseMoved, view, CGPoint(x: 40, y: 18)))
        let originalRenders = view.renderPasses
        view.theme = .dark
        XCTAssertEqual(view.renderPasses, originalRenders)
    }

    func testHoldAndMenuStartWhereTheViewIsDrawn() throws {
        let frame = CGRect(x: 0, y: 0, width: 300, height: 400)
        let window = PointerWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        let view = try makeView(Self.fixture("hit-offset-pill"), window: window)
        let savedSchedule = LoomView.scheduleLongPressWork
        var pendingLongPress: DispatchWorkItem?
        LoomView.scheduleLongPressWork = { _, item in pendingLongPress = item }
        defer { LoomView.scheduleLongPressWork = savedSchedule }
        func hold(_ p: CGPoint) throws {
            pendingLongPress = nil
            let down = try event(.leftMouseDown, view, p)
            window.cursor = down.locationInWindow
            view.mouseDown(with: down)
            if let item = pendingLongPress, !item.isCancelled { item.perform() }
            view.mouseUp(with: try event(.leftMouseUp, view, p))
        }
        try hold(CGPoint(x: 20, y: 15))
        XCTAssertEqual(int(view, "holds"), 0)
        try hold(CGPoint(x: 180, y: 215))
        XCTAssertEqual(int(view, "holds"), 1)
        view.rightMouseDown(with: try event(.rightMouseDown, view, CGPoint(x: 20, y: 15)))
        XCTAssertEqual(int(view, "menus"), 0)
        view.rightMouseDown(with: try event(.rightMouseDown, view, CGPoint(x: 180, y: 215)))
        XCTAssertEqual(int(view, "menus"), 1)
    }

    func testAccessibilityTooltipAndTreeFramesAreDrawn() throws {
        let view = try makeView(Self.fixture("hit-offset-accessibility-tooltip-and-tree-frames-are-drawn"))
        let pill = try XCTUnwrap(view.element(id: "pill"))
        let drawn = CGRect(x: 150, y: 200, width: 60, height: 30)
        XCTAssertEqual(view.rect(of: pill), drawn)
        let window = try XCTUnwrap(view.window)
        XCTAssertEqual(view.screenFrame(pill, clipped: true), window.convertToScreen(view.convert(drawn, to: nil)))
        let tree = view.agentTree(limit: 50)
        XCTAssertTrue(tree.contains { ($0["frame"] as? [Int]) == [150, 200, 60, 30] })
    }

    func testAnAboveNativesViewMovedWithOffsetTakesItsDrawnClicks() throws {
        let view = try makeView(Self.fixture("hit-offset-an-above-natives-view-moved-with-offset-takes-its-drawn-clicks"))
        let native = try XCTUnwrap(boxes["under"])
        let container = try XCTUnwrap(view.superview)
        func hit(_ p: CGPoint) -> NSView? { container.hitTest(container.convert(p, to: container.superview)) }
        XCTAssertNotNil(view.raisedView)
        XCTAssertTrue(hit(CGPoint(x: 130, y: 210)) === view)
        XCTAssertTrue(hit(CGPoint(x: 10, y: 10)) === native)
        try click(view, CGPoint(x: 130, y: 210))
        XCTAssertEqual(int(view, "taps"), 1)
    }

    func testAnAboveNativesViewInsideAScrollMovedWithOffset() throws {
        let view = try makeView(Self.fixture("hit-offset-an-above-natives-view-inside-a-scroll-moved-with-offset")) {
            $0.hostedViewsFollowScroll = true
            $0.aboveNativesInScrolls = true
        }
        let avatar = try XCTUnwrap(boxes["avatar"])
        func hit(_ p: CGPoint) -> NSView? { view.hitTest(view.convert(p, to: view.superview)) }
        XCTAssertNotNil(view.raisedView)
        XCTAssertTrue(hit(CGPoint(x: 70, y: 92)) === view)
        XCTAssertTrue(hit(CGPoint(x: 30, y: 20)) === avatar)
        try click(view, CGPoint(x: 70, y: 92))
        XCTAssertEqual(int(view, "taps"), 1)
    }
}
